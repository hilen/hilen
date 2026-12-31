#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE
#include "hilen_net.h"
#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <afunix.h>
#include <iphlpapi.h>
#define SHUT_RDWR SD_BOTH
#define MSG_NOSIGNAL 0
#define poll WSAPoll
#else
#include <arpa/inet.h>
#include <fcntl.h>
#include <poll.h>
#include <ifaddrs.h>
#include <netdb.h>
#include <sys/un.h>
#endif
#include <errno.h>
#include <limits.h>
#include <pthread.h>
#include <stdio.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#ifdef __APPLE__
#include <TargetConditionals.h>
#if TARGET_OS_IOS
#include <CoreFoundation/CoreFoundation.h>
#include <Security/Security.h>
__asm__(".linker_option \"-framework\", \"CoreFoundation\"");
__asm__(".linker_option \"-framework\", \"Security\"");
#endif
#endif
#ifdef _WIN32
#define close closesocket
#endif

#ifdef _WIN32
static pthread_once_t startup = PTHREAD_ONCE_INIT;
static int startup_error = 0;

static void start_winsock(void) {
    WSADATA data = {};
    startup_error = WSAStartup(MAKEWORD(2, 2), &data);
}

static int socket_error(void) {
    int code = WSAGetLastError();
    if (code == WSAEWOULDBLOCK) return EAGAIN;
    if (code == WSAEINTR) return EINTR;
    return code;
}
#else
static int socket_error(void) { return errno; }
#endif

static thread_local int failure = 0;

static HilenSocket* failed(int fd) {
    failure = socket_error();
    if (fd >= 0) close(fd);
    return nullptr;
}

static bool configure(int fd) {
#ifdef _WIN32
    u_long enabled = 1;
    return !ioctlsocket(fd, FIONBIO, &enabled);
#else
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) < 0 || fcntl(fd, F_SETFL, O_NONBLOCK) < 0)
        return false;
#ifdef SO_NOSIGPIPE
    int yes = 1;
    if (setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes) < 0) return false;
#endif
    return true;
#endif
}

static HilenSocket* owned(int fd) {
    HilenSocket* s = malloc(sizeof *s);
    if (!s) return failed(fd);
    s->refs = 1;
    s->stopped = false;
    s->fd = fd;
    return s;
}

static socklen_t numeric(const char* address, int64_t port, struct sockaddr_storage* addr) {
#ifdef _WIN32
    pthread_once(&startup, start_winsock);
    if (startup_error) return 0;
#endif
    if (port < 0 || port > 65535) return 0;
    struct sockaddr_in* v4 = (struct sockaddr_in*)addr;
    struct sockaddr_in6* v6 = (struct sockaddr_in6*)addr;
    if (inet_pton(AF_INET, address, &v4->sin_addr) == 1) {
        v4->sin_family = AF_INET;
        v4->sin_port = htons(port);
        return sizeof *v4;
    }
    if (inet_pton(AF_INET6, address, &v6->sin6_addr) == 1) {
        v6->sin6_family = AF_INET6;
        v6->sin6_port = htons(port);
        return sizeof *v6;
    }
    return 0;
}

HILEN_CALL HilenSocket* tcp_open(const char* address, int64_t port, int32_t server) {
    struct sockaddr_storage addr = {};
    socklen_t size = numeric(address, port, &addr);
    if (!size) { failure = EINVAL; return nullptr; }
    int fd = socket(addr.ss_family, SOCK_STREAM, 0);
    if (fd < 0 || !configure(fd)) return failed(fd);
    if (server) {
        int yes = 1;
        if (setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (const char*)&yes, sizeof yes) < 0 ||
            bind(fd, (struct sockaddr*)&addr, size) < 0 || listen(fd, 128) < 0)
            return failed(fd);
    } else if (connect(fd, (struct sockaddr*)&addr, size) < 0 && socket_error() != EINPROGRESS && socket_error() != EAGAIN) {
        return failed(fd);
    }
    return owned(fd);
}

HILEN_CALL HilenSocket* tcp_take(HilenSocket* listener) {
    if (listener->stopped) {
        failure = ECANCELED;
        return nullptr;
    }
    int fd = accept(listener->fd, nullptr, nullptr);
    if (fd < 0 || !configure(fd)) return failed(fd);
    return owned(fd);
}

HILEN_CALL bool tcp_stopped(HilenSocket* s) { return s->stopped; }

HILEN_CALL void tcp_cancel(HilenSocket* s) {
    s->stopped = true;
    shutdown(s->fd, SHUT_RDWR);
}

HILEN_CALL void tcp_stop(HilenSocket* s) {
    if (atomic_exchange(&s->stopped, true)) return;
    tcp_wake_acceptors(s);
    // A listening socket on macOS need not wake on shutdown.
    struct sockaddr_storage addr = {};
    socklen_t len = sizeof addr;
    if (getsockname(s->fd, (struct sockaddr*)&addr, &len) == 0) {
        struct sockaddr_in* v4 = (struct sockaddr_in*)&addr;
        struct sockaddr_in6* v6 = (struct sockaddr_in6*)&addr;
        if (addr.ss_family == AF_INET && v4->sin_addr.s_addr == INADDR_ANY) v4->sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        if (addr.ss_family == AF_INET6 && IN6_IS_ADDR_UNSPECIFIED(&v6->sin6_addr)) v6->sin6_addr = in6addr_loopback;
        int fd = socket(addr.ss_family, SOCK_STREAM, 0);
        if (fd >= 0) {
            if (configure(fd)) connect(fd, (struct sockaddr*)&addr, len);
            close(fd);
        }
    }
    shutdown(s->fd, SHUT_RDWR);
}

HILEN_CALL void tcp_retain(HilenSocket* s) { atomic_fetch_add(&s->refs, 1); }
HILEN_CALL void tcp_release(HilenSocket* s) {
    if (atomic_fetch_sub(&s->refs, 1) == 1) {
        close(s->fd);
        free(s);
    }
}
HILEN_CALL int32_t tcp_fd(HilenSocket* s) { return s->fd; }

HILEN_CALL HilenSocket* hl_net_duplicate(int32_t fd) {
#ifdef _WIN32
    return nullptr;
#else
    int copy = fcntl(fd, F_DUPFD_CLOEXEC, 0);
    return copy < 0 ? failed(-1) : owned(copy);
#endif
}

HILEN_CALL int32_t hl_net_peer_port(int32_t fd) {
    struct sockaddr_storage peer = {};
    socklen_t size = sizeof peer;
    if (getpeername(fd, (struct sockaddr*)&peer, &size)) return -1;
    if (peer.ss_family == AF_INET) return ntohs(((struct sockaddr_in*)&peer)->sin_port);
    if (peer.ss_family == AF_INET6) return ntohs(((struct sockaddr_in6*)&peer)->sin6_port);
    return -1;
}

HILEN_CALL int32_t hl_net_retry(void) {
    return failure == EAGAIN || failure == EWOULDBLOCK || failure == EINTR;
}

HILEN_CALL int32_t hl_net_idle(int32_t fd) {
    char byte = 0;
    if (recv(fd, &byte, 1, MSG_PEEK) >= 0) return 0;
    int error = socket_error();
    return error == EAGAIN || error == EWOULDBLOCK;
}

HILEN_CALL char* hl_net_roots(void) {
    const char* path = getenv("SSL_CERT_FILE");
    const char* paths[] = {"/etc/ssl/cert.pem", "/etc/ssl/certs/ca-certificates.crt",
                           "/etc/pki/tls/certs/ca-bundle.crt", "/etc/ssl/certs/ca-bundle.crt"};
    FILE* file = NULL;
    if (path && *path) file = fopen(path, "rb");
    else for (size_t i = 0; !file && i < sizeof paths / sizeof *paths; i++) file = fopen(paths[i], "rb");
    if (!file) return NULL;
    long length = fseek(file, 0, SEEK_END) ? -1 : ftell(file);
    char* data = NULL;
    if (length > 0 && length <= 16 * 1024 * 1024 && !fseek(file, 0, SEEK_SET)) {
        data = malloc((size_t)length + 1);
        if (data && fread(data, 1, length, file) == (size_t)length) data[length] = 0;
        else {
            free(data);
            data = NULL;
        }
    }
    fclose(file);
    return data;
}

HILEN_CALL bool hl_net_use_system_trust(void) {
#if (defined(__APPLE__) && TARGET_OS_IOS) || (defined(__ANDROID__) && defined(HILEN_MOBILE))
    const char* path = getenv("SSL_CERT_FILE");
    return !path || !*path;
#else
    return false;
#endif
}

HILEN_CALL bool hl_net_verify_server(const char* host, void* chain, HilenCertificateReader next) {
#if defined(__ANDROID__) && defined(HILEN_MOBILE)
    return hl_android_verify_server(host, chain, next);
#elif defined(__APPLE__) && TARGET_OS_IOS
    if (!host || !*host) return false;
    CFStringRef name = CFStringCreateWithCString(NULL, host, kCFStringEncodingUTF8);
    if (!name) return false;
    SecPolicyRef policy = SecPolicyCreateSSL(true, name);
    CFRelease(name);
    if (!policy) return false;

    CFMutableArrayRef certificates = CFArrayCreateMutable(NULL, 0, &kCFTypeArrayCallBacks);
    SecTrustRef trust = NULL;
    bool valid = false;
    if (!certificates) goto done;
    const uint8_t* bytes = NULL;
    size_t length = 0;
    while (next(&chain, &bytes, &length)) {
        if (!bytes || !length || length > LONG_MAX) goto done;
        CFDataRef der = CFDataCreate(NULL, bytes, (CFIndex)length);
        if (!der) goto done;
        SecCertificateRef certificate = SecCertificateCreateWithData(NULL, der);
        CFRelease(der);
        if (!certificate) goto done;
        CFArrayAppendValue(certificates, certificate);
        CFRelease(certificate);
    }
    if (CFArrayGetCount(certificates) &&
        SecTrustCreateWithCertificates(certificates, policy, &trust) == errSecSuccess &&
        SecTrustSetNetworkFetchAllowed(trust, false) == errSecSuccess)
        valid = SecTrustEvaluateWithError(trust, NULL);
done:
    if (trust) CFRelease(trust);
    if (certificates) CFRelease(certificates);
    CFRelease(policy);
    return valid;
#else
    return false;
#endif
}

HILEN_CALL int64_t tcp_port(HilenSocket* s) {
    struct sockaddr_storage addr = {};
    socklen_t len = sizeof addr;
    if (getsockname(s->fd, (struct sockaddr*)&addr, &len) < 0) {
        failure = socket_error();
        return -1;
    }
    return ntohs(addr.ss_family == AF_INET ? ((struct sockaddr_in*)&addr)->sin_port : ((struct sockaddr_in6*)&addr)->sin6_port);
}

HILEN_CALL int64_t tcp_ready(HilenSocket* s) {
    struct pollfd p = { .fd = s->fd, .events = POLLOUT };
    int ready = poll(&p, 1, 0);
    if (ready == 0 || (ready < 0 && errno == EINTR)) return 0;
    int error = 0;
    socklen_t len = sizeof error;
    if (ready < 0 || getsockopt(s->fd, SOL_SOCKET, SO_ERROR, (char*)&error, &len) < 0)
        error = socket_error();
    failure = error;
    return error ? -1 : 1;
}

HILEN_CALL Text hilen_tcp_error(void) {
    if (failure == EAGAIN || failure == EWOULDBLOCK || failure == EINTR) return Text_of_c("");
#ifdef _WIN32
    char message[512] = {};
    if (failure >= WSABASEERR && FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
                                                NULL, failure, 0, message, sizeof message, NULL))
        return Text_of_c(message);
#endif
    return Text_of_c(strerror(failure));
}

HILEN_CALL Result_Text hilen_tcp_receive(int32_t fd) {
    char bytes[16384] = {};
    ssize_t n = recv(fd, bytes, sizeof bytes, 0);
    if (n >= 0) return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_new(bytes, n) } };
    failure = socket_error();
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { hilen_tcp_error() } };
}

HILEN_CALL int64_t hilen_tcp_send(int32_t fd, TextView data, int64_t offset) {
    if (offset < 0 || offset >= data.length) {
        failure = EINVAL;
        return -1;
    }
    ssize_t n = send(fd, data.bytes + offset, (size_t)(data.length - offset), MSG_NOSIGNAL);
    if (n < 0) failure = socket_error();
    return n;
}

HILEN_CALL int64_t tcp_read_buffer(int32_t fd, uint8_t* data, size_t count) {
    if (!count) return 0;
    ssize_t n = recv(fd, (char*)data, count, 0);
    if (n < 0) failure = socket_error();
    return n;
}

HILEN_CALL int64_t tcp_send_buffer(int32_t fd, const uint8_t* data, size_t count, int64_t offset) {
    return hilen_tcp_send(fd, (TextView){.bytes = (const char*)data, .length = (int64_t)count}, offset);
}

static thread_local char lookup_error[256] = {};
HILEN_CALL const char* hl_net_lookup_error(void) { return lookup_error; }
static void* lookup_failure(const char* reason) {
    snprintf(lookup_error, sizeof lookup_error, "%s", reason);
    return NULL;
}
typedef struct Lookup {
    char name[254];
    int family;
#ifdef _WIN32
    HANDLE wake;
#else
    int wake[2];
#endif
    char address[INET6_ADDRSTRLEN];
    int error;
    atomic_int refs;
    atomic_bool ready;
} Lookup;

static atomic_int outstanding = 0;

HILEN_CALL void hl_net_lookup_drop(void* handle) {
    Lookup* query = handle;
    if (atomic_fetch_sub(&query->refs, 1) == 1) {
#ifdef _WIN32
        CloseHandle(query->wake);
#else
        close(query->wake[0]);
        close(query->wake[1]);
#endif
        free(query);
    }
}

static void* resolve(void* handle) {
    Lookup* query = handle;
    struct addrinfo hints = { .ai_family = query->family, .ai_socktype = SOCK_STREAM };
    struct addrinfo* answer = NULL;
    query->error = getaddrinfo(query->name, NULL, &hints, &answer);
    if (!query->error) {
        struct addrinfo* selected = answer;
        if (query->family == AF_UNSPEC) {
            for (struct addrinfo* item = answer; item; item = item->ai_next) {
                if (item->ai_family == AF_INET) { selected = item; break; }
            }
        }
        query->error = getnameinfo(selected->ai_addr, selected->ai_addrlen, query->address,
                                   sizeof query->address, NULL, 0, NI_NUMERICHOST);
        freeaddrinfo(answer);
    }
    atomic_store(&query->ready, true);
#ifdef _WIN32
    SetEvent(query->wake);
#else
    shutdown(query->wake[1], SHUT_WR);
#endif
    atomic_fetch_sub(&outstanding, 1);
    hl_net_lookup_drop(query);
    return NULL;
}

HILEN_CALL void* hl_net_lookup(const char* host, int32_t version) {
    if (!*host || strlen(host) > 253) return lookup_failure("invalid server name");
    Lookup* query = calloc(1, sizeof *query);
    if (!query) return lookup_failure("out of memory");
#ifdef _WIN32
    pthread_once(&startup, start_winsock);
    if (startup_error || !(query->wake = CreateEventW(NULL, TRUE, FALSE, NULL))) {
        free(query);
        return lookup_failure("cannot start resolver");
    }
    query->refs = 1;
#else
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, query->wake)) {
        free(query);
        return lookup_failure(strerror(errno));
    }
    query->refs = 1;
    if (fcntl(query->wake[0], F_SETFD, FD_CLOEXEC) || fcntl(query->wake[1], F_SETFD, FD_CLOEXEC)) {
        int error = errno;
        hl_net_lookup_drop(query);
        return lookup_failure(strerror(error));
    }
#endif
    strcpy(query->name, host);
    query->family = version == 6 ? AF_INET6 : version == 4 ? AF_INET : AF_UNSPEC;
    struct in_addr ip = {};
    if (version != 6 && inet_pton(AF_INET, host, &ip) == 1) {
        inet_ntop(AF_INET, &ip, query->address, sizeof query->address);
        query->ready = true;
        return query;
    }
    pthread_t worker = 0;
    query->refs = 2;
    if (atomic_fetch_add(&outstanding, 1) >= 128 || pthread_create(&worker, NULL, resolve, query)) {
        atomic_fetch_sub(&outstanding, 1);
        query->refs = 1;
        hl_net_lookup_drop(query);
        return lookup_failure("resolver unavailable");
    }
    pthread_detach(worker);
    return query;
}

HILEN_CALL const char* hl_net_lookup_poll(void* handle, double seconds) {
    Lookup* query = handle;
#ifdef _WIN32
    if (!atomic_load(&query->ready))
        return WaitForSingleObject(query->wake, (DWORD)(seconds * 1000)) == WAIT_OBJECT_0 ? "" : lookup_failure("lookup timed out");
#else
    if (!atomic_load(&query->ready)) return hilen_net_wait(query->wake[0], false, seconds) > 0 ? "" : lookup_failure("lookup timed out");
#endif
    if (query->error) return lookup_failure(gai_strerror(query->error));
    return query->address;
}

HILEN_CALL const char* hl_address(HilenSocket* s, int32_t remote) {
    static thread_local char result[128] = {};
    struct sockaddr_storage addr = {};
    socklen_t len = sizeof addr;
    struct sockaddr* p = (struct sockaddr*)&addr;
    if ((remote ? getpeername(s->fd, p, &len) : getsockname(s->fd, p, &len))) {
        failure = socket_error();
        return "";
    }
    if (getnameinfo(p, len, result, sizeof result, NULL, 0, NI_NUMERICHOST)) { failure = EINVAL; return ""; }
    return result;
}

HILEN_CALL const char* hl_interface(int64_t index) {
    static thread_local char result[256] = {};
#ifdef _WIN32
    ULONG size = 0;
    ULONG flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    if (GetAdaptersAddresses(AF_UNSPEC, flags, NULL, NULL, &size) != ERROR_BUFFER_OVERFLOW) return NULL;
    IP_ADAPTER_ADDRESSES* list = malloc(size);
    if (!list || GetAdaptersAddresses(AF_UNSPEC, flags, NULL, list, &size)) {
        free(list);
        return NULL;
    }
    result[0] = 0;
    for (IP_ADAPTER_ADDRESSES* item = list; item; item = item->Next) {
        for (IP_ADAPTER_UNICAST_ADDRESS* a = item->FirstUnicastAddress; a; a = a->Next) {
            if (index-- != 0) continue;
            char ip[128] = {};
            if (!getnameinfo(a->Address.lpSockaddr, a->Address.iSockaddrLength, ip, sizeof ip, NULL, 0, NI_NUMERICHOST))
                snprintf(result, sizeof result, "%s %s", item->AdapterName, ip);
        }
    }
    free(list);
#else
    struct ifaddrs* list = NULL;
    if (getifaddrs(&list)) { failure = socket_error(); return NULL; }
    result[0] = 0;
    for (struct ifaddrs* i = list; i; i = i->ifa_next) {
        struct sockaddr* a = i->ifa_addr;
        if (!a || (a->sa_family != AF_INET && a->sa_family != AF_INET6)) continue;
        if (index-- != 0) continue;
        char ip[128] = {};
        socklen_t len = a->sa_family == AF_INET ? sizeof(struct sockaddr_in) : sizeof(struct sockaddr_in6);
        if (!getnameinfo(a, len, ip, sizeof ip, NULL, 0, NI_NUMERICHOST))
            snprintf(result, sizeof result, "%s %s", i->ifa_name, ip);
        break;
    }
    freeifaddrs(list);
#endif
    return result;
}

HILEN_CALL HilenSocket* hl_udp_open(const char* address, int64_t port, int32_t server) {
    struct sockaddr_storage addr = {};
    socklen_t len = numeric(address, port, &addr);
    if (!len) { failure = EINVAL; return nullptr; }
    int fd = socket(addr.ss_family, SOCK_DGRAM, 0);
    if (fd < 0 || !configure(fd)) return failed(fd);
    struct sockaddr* a = (struct sockaddr*)&addr;
    if (server ? bind(fd, a, len) : connect(fd, a, len)) return failed(fd);
    return owned(fd);
}

HILEN_CALL HilenSocket* hl_unix_open(const char* path, int32_t server) {
#ifdef _WIN32
    pthread_once(&startup, start_winsock);
#endif
    struct sockaddr_un address = { .sun_family = AF_UNIX };
    if (!*path || strlen(path) >= sizeof address.sun_path) {
        errno = EINVAL;
        return failed(-1);
    }
    strcpy(address.sun_path, path);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0 || !configure(fd)) return failed(fd);
    if (server) {
        if (bind(fd, (struct sockaddr*)&address, sizeof address) || listen(fd, 128))
            return failed(fd);
    } else if (connect(fd, (struct sockaddr*)&address, sizeof address)) return failed(fd);
    return owned(fd);
}
