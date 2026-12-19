#include "hilen_tls.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <openssl/err.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

extern int32_t hilen_net_wait(int32_t fd, bool writing, double seconds);

static _Thread_local char message[512];

static void *failed(const char *reason) {
    snprintf(message, sizeof message, "%s", reason);
    return NULL;
}

static void *ssl_failure(void) {
    unsigned long error = ERR_get_error();
    if (!error) return failed("TLS operation failed");
    ERR_error_string_n(error, message, sizeof message);
    return NULL;
}

char *hl_tls_error(void) { return strdup(message); }
void hl_tls_free(char *text) { free(text); }

static double now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec + ts.tv_nsec * 1e-9;
}

static bool wait_for(int fd, bool writing, double seconds) {
    int result = seconds > 0 ? hilen_net_wait(fd, writing, seconds) : 0;
    if (result == 1) return true;
    failed(result == 0 ? "socket timed out" : "socket wait cancelled");
    return false;
}

typedef struct Stream {
    atomic_int refs;
    SSL *ssl;
    int fd;
    double end;
    bool eof, reusable, broken;
    unsigned char partial[4];
    size_t held;
    char *host, *trust, *request;
    int port;
    size_t sent;
} Stream;

static void destroy(Stream *s) {
    if (!s->broken && SSL_is_init_finished(s->ssl)) SSL_shutdown(s->ssl);
    SSL_free(s->ssl);
    close(s->fd);
    free(s->host);
    free(s->trust);
    free(s->request);
    free(s);
}

#ifdef MSG_NOSIGNAL
static BIO_METHOD *quiet = NULL;
static pthread_once_t quiet_once = PTHREAD_ONCE_INIT;

// The socket of OpenSSL writes without this flag, and on Linux a write to a
// closed connection then ends the whole program.
static int quiet_write(BIO *bio, const char *data, int size) {
    int sent = (int)send((int)(intptr_t)BIO_get_data(bio), data, (size_t)size, MSG_NOSIGNAL);
    BIO_clear_retry_flags(bio);
    if (sent <= 0 && BIO_sock_should_retry(sent)) BIO_set_retry_write(bio);
    return sent;
}

static int quiet_read(BIO *bio, char *data, int size) {
    int got = (int)recv((int)(intptr_t)BIO_get_data(bio), data, (size_t)size, 0);
    BIO_clear_retry_flags(bio);
    if (got == 0) BIO_set_flags(bio, BIO_FLAGS_IN_EOF);
    else if (got < 0 && BIO_sock_should_retry(got)) BIO_set_retry_read(bio);
    return got;
}

static long quiet_control(BIO *bio, int command, long number, void *pointer) {
    if (command == BIO_CTRL_EOF) return BIO_test_flags(bio, BIO_FLAGS_IN_EOF) != 0;
    return command == BIO_CTRL_FLUSH;
}

static void make_quiet(void) {
    quiet = BIO_meth_new(BIO_get_new_index() | BIO_TYPE_SOURCE_SINK, "quiet socket");
    if (!quiet) return;
    BIO_meth_set_write(quiet, quiet_write);
    BIO_meth_set_read(quiet, quiet_read);
    BIO_meth_set_ctrl(quiet, quiet_control);
}

static bool attach(SSL *ssl, int fd) {
    pthread_once(&quiet_once, make_quiet);
    BIO *bio = quiet ? BIO_new(quiet) : NULL;
    if (!bio) return false;
    BIO_set_data(bio, (void *)(intptr_t)fd);
    BIO_set_init(bio, 1);
    SSL_set_bio(ssl, bio, bio);
    return true;
}
#else
static bool attach(SSL *ssl, int fd) { return SSL_set_fd(ssl, fd); }
#endif

static Stream *stream(SSL_CTX *ctx, int fd) {
    Stream *s = calloc(1, sizeof *s);
    if (!s) return failed("out of memory");
    s->refs = 1;
    s->fd = fcntl(fd, F_DUPFD_CLOEXEC, 0);
    if (s->fd < 0) {
        free(s);
        return failed(strerror(errno));
    }
    s->ssl = SSL_new(ctx);
    if (!s->ssl || !attach(s->ssl, s->fd)) {
        SSL_free(s->ssl);
        close(s->fd);
        free(s);
        return ssl_failure();
    }
    s->end = now() + 10;
    return s;
}

static bool certificates(SSL_CTX *ctx, const char *pem, bool server) {
    BIO *bio = BIO_new_mem_buf(pem, -1);
    if (!bio) return false;
    bool any = false;
    for (;;) {
        X509 *cert = PEM_read_bio_X509(bio, NULL, NULL, NULL);
        if (!cert) break;
        int ok = server ? (any ? SSL_CTX_add1_chain_cert(ctx, cert) : SSL_CTX_use_certificate(ctx, cert))
                        : X509_STORE_add_cert(SSL_CTX_get_cert_store(ctx), cert);
        X509_free(cert);
        if (!ok) {
            BIO_free(bio);
            return false;
        }
        any = true;
    }
    BIO_free(bio);
    if (!any || ERR_GET_REASON(ERR_peek_last_error()) != PEM_R_NO_START_LINE) return false;
    ERR_clear_error();
    return true;
}

static int no_password(char *buf, int size, int writing, void *arg) {
    return 0;
}

static const unsigned char http[] = "\x08http/1.1";

static int negotiate(SSL *ssl, const unsigned char **out, unsigned char *len,
                     const unsigned char *in, unsigned int size, void *arg) {
    int status = SSL_select_next_proto((unsigned char **)out, len, http, sizeof http - 1, in, size);
    return status == OPENSSL_NPN_NEGOTIATED ? SSL_TLSEXT_ERR_OK : SSL_TLSEXT_ERR_ALERT_FATAL;
}

TlsSettings hl_tls_load(const char *cert, const char *key) {
    ERR_clear_error();
    SSL_CTX *ctx = SSL_CTX_new(TLS_server_method());
    if (!ctx) return ssl_failure();
    SSL_CTX_set_alpn_select_cb(ctx, negotiate, NULL);
    BIO *input = BIO_new_mem_buf(key, -1);
    EVP_PKEY *secret = input ? PEM_read_bio_PrivateKey(input, NULL, no_password, NULL) : NULL;
    BIO_free(input);
    bool ok = secret && SSL_CTX_set_min_proto_version(ctx, TLS1_2_VERSION)
        && certificates(ctx, cert, true) && SSL_CTX_use_PrivateKey(ctx, secret)
        && SSL_CTX_check_private_key(ctx);
    EVP_PKEY_free(secret);
    if (ok) return ctx;
    SSL_CTX_free(ctx);
    return ssl_failure();
}

void hl_tls_retain(TlsSettings settings) { SSL_CTX_up_ref(settings); }
void hl_tls_release(TlsSettings settings) { SSL_CTX_free(settings); }

TlsClient hl_tls_accept(TlsSettings settings, int32_t fd) {
    Stream *s = stream(settings, fd);
    if (s) SSL_set_accept_state(s->ssl);
    return s;
}

void hl_tls_clone(TlsClient client) {
    Stream *s = client;
    atomic_fetch_add(&s->refs, 1);
}

void hl_tls_close(TlsClient client) {
    Stream *s = client;
    if (atomic_fetch_sub(&s->refs, 1) == 1) destroy(s);
}
void hl_tls_begin(TlsClient client) { ((Stream *)client)->end = now() + 10; }

static bool retry(Stream *s, int result) {
    int error = SSL_get_error(s->ssl, result);
    if (error == SSL_ERROR_WANT_READ || error == SSL_ERROR_WANT_WRITE) {
        if (wait_for(s->fd, error == SSL_ERROR_WANT_WRITE, s->end - now())) return true;
    } else if (error == SSL_ERROR_ZERO_RETURN) {
        s->eof = true;
        failed(s->held ? "incomplete UTF-8" : "connection closed");
        return false;
    } else {
        long verify = SSL_get_verify_result(s->ssl);
        if (verify == X509_V_ERR_HOSTNAME_MISMATCH || verify == X509_V_ERR_IP_ADDRESS_MISMATCH)
            failed("certificate not valid for name");
        else if (verify == X509_V_ERR_DEPTH_ZERO_SELF_SIGNED_CERT || verify == X509_V_ERR_SELF_SIGNED_CERT_IN_CHAIN ||
                 verify == X509_V_ERR_UNABLE_TO_GET_ISSUER_CERT_LOCALLY || verify == X509_V_ERR_UNABLE_TO_VERIFY_LEAF_SIGNATURE)
            failed("UnknownIssuer");
        else if (verify != X509_V_OK) failed(X509_verify_cert_error_string(verify));
        else ssl_failure();
    }
    s->broken = true;
    return false;
}

int32_t hl_handshake(TlsClient client, double seconds) {
    Stream *s = client;
    s->end = now() + seconds;
    for (;;) {
        ERR_clear_error();
        int result = SSL_do_handshake(s->ssl);
        if (result == 1) return 0;
        if (!retry(s, result)) return -1;
    }
}

int32_t hl_outbound_handshake(TlsOutbound handle, double seconds) {
    return hl_handshake(handle, seconds);
}

static int send_buffer(Stream *s, const char *data, size_t size, size_t *sent, bool once) {
    while (*sent < size) {
        ERR_clear_error();
        size_t written;
        int result = SSL_write_ex(s->ssl, data + *sent, size - *sent, &written);
        if (result) *sent += written;
        else if (!retry(s, result)) return -1;
        else if (once) return 0;
    }
    return 1;
}

int32_t hl_tls_write(TlsClient client, const char *data) {
    size_t sent = 0;
    return send_buffer(client, data, strlen(data), &sent, false) == 1 ? 0 : -1;
}

TlsClient hl_tls_connect(int32_t fd, const char *host, const char *trust) {
    return hl_outbound(fd, host, trust, "");
}

int32_t hl_tls_write_bytes(TlsClient client, const uint8_t *data, size_t count, double seconds) {
    Stream *s = client;
    s->end = now() + seconds;
    size_t sent = 0;
    return send_buffer(s, (const char *)data, count, &sent, false) == 1 ? 0 : -1;
}

int64_t hl_tls_read_into(TlsClient client, uint8_t *data, size_t count, double seconds) {
    Stream *s = client;
    if (!count) return 0;
    if (s->held) {
        size_t n = count < s->held ? count : s->held;
        memcpy(data, s->partial, n);
        s->held -= n;
        memmove(s->partial, s->partial + n, s->held);
        return (int64_t)n;
    }
    if (s->eof) return 0;
    s->end = now() + seconds;
    for (;;) {
        ERR_clear_error();
        size_t n;
        int result = SSL_read_ex(s->ssl, data, count, &n);
        if (result == 1) return (int64_t)n;
        if (!retry(s, result)) return s->eof ? 0 : -1;
    }
}

static int complete(const unsigned char *data, int size) {
    int i = 0;
    while (i < size) {
        unsigned char first = data[i];
        if (!first) return -1;
        if (first < 128) { i++; continue; }
        if (first < 194 || first > 244) return -1;
        int width = first < 224 ? 2 : first < 240 ? 3 : 4;
        for (int j = 1; j < width; j++) {
            if (i + j >= size) return i;
            unsigned char byte = data[i + j];
            if (byte < 128 || byte > 191) return -1;
            if (j == 1 && ((first == 224 && byte < 160) || (first == 237 && byte >= 160) ||
                           (first == 240 && byte < 144) || (first == 244 && byte >= 144))) return -1;
        }
        i += width;
    }
    return size;
}

static char *receive(Stream *s, bool once) {
    unsigned char data[16385];
    for (;;) {
        memcpy(data, s->partial, s->held);
        ERR_clear_error();
        int n = SSL_read(s->ssl, data + s->held, 16384 - s->held);
        if (n <= 0) {
            if (!retry(s, n)) return s->eof && !s->held ? strdup("") : NULL;
            if (once) return strdup("");
            continue;
        }
        n += s->held;
        int end = complete(data, n);
        if (end < 0) return failed("invalid UTF-8 or zero byte");
        s->held = n - end;
        memcpy(s->partial, data + end, s->held);
        if (end || once) return strndup((char *)data, end);
    }
}

char *hl_tls_read(TlsClient client) { return receive(client, false); }

TlsOutbound hl_outbound(int32_t fd, const char *host, const char *trust, const char *request) {
    if (!*host) return failed("invalid server name");
    struct sockaddr_storage peer;
    socklen_t size = sizeof peer;
    if (getpeername(fd, (struct sockaddr *)&peer, &size) || (peer.ss_family != AF_INET && peer.ss_family != AF_INET6))
        return failed("expected an IP peer");
    ERR_clear_error();
    SSL_CTX *ctx = SSL_CTX_new(TLS_client_method());
    if (!ctx) return ssl_failure();
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, NULL);
    if (!SSL_CTX_set_min_proto_version(ctx, TLS1_2_VERSION) ||
        !(*trust ? certificates(ctx, trust, false) : SSL_CTX_set_default_verify_paths(ctx))) {
        SSL_CTX_free(ctx);
        return ssl_failure();
    }
    Stream *s = stream(ctx, fd);
    SSL_CTX_free(ctx);
    if (!s) return NULL;
    SSL_set_connect_state(s->ssl);
    SSL_set_hostflags(s->ssl, X509_CHECK_FLAG_NO_PARTIAL_WILDCARDS | X509_CHECK_FLAG_NEVER_CHECK_SUBJECT);
    struct in6_addr ip;
    int valid = (inet_pton(AF_INET, host, &ip) == 1 || inet_pton(AF_INET6, host, &ip) == 1)
        ? X509_VERIFY_PARAM_set1_ip_asc(SSL_get0_param(s->ssl), host)
        : SSL_set1_host(s->ssl, host) && SSL_set_tlsext_host_name(s->ssl, host);
    if (!valid || SSL_set_alpn_protos(s->ssl, http, sizeof http - 1)) {
        destroy(s);
        return ssl_failure();
    }
    s->host = strdup(host);
    s->port = ntohs(peer.ss_family == AF_INET ? ((struct sockaddr_in *)&peer)->sin_port : ((struct sockaddr_in6 *)&peer)->sin6_port);
    s->trust = strdup(trust);
    s->request = strdup(request);
    if (!s->host || !s->trust || !s->request) {
        destroy(s);
        return failed("out of memory");
    }
    return s;
}

char *hl_outbound_poll(TlsOutbound handle, double seconds) {
    Stream *s = handle;
    s->end = now() + seconds;
    int status = send_buffer(s, s->request, strlen(s->request), &s->sent, true);
    if (status < 0) return NULL;
    return status ? receive(s, true) : strdup("");
}

bool hl_outbound_eof(TlsOutbound handle) { return ((Stream *)handle)->eof; }
void hl_recycle(TlsOutbound handle) { ((Stream *)handle)->reusable = true; }

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static Stream *idle[16];
static int count;

static bool clean(Stream *s) {
    char byte;
    if (s->broken || s->eof || s->held || SSL_pending(s->ssl)) return false;
    return recv(s->fd, &byte, 1, MSG_PEEK | MSG_DONTWAIT) < 0 && (errno == EAGAIN || errno == EWOULDBLOCK);
}

static Stream *take(int index) {
    Stream *s = idle[index];
    count--;
    memmove(idle + index, idle + index + 1, (count - index) * sizeof *idle);
    return s;
}

static bool matches(Stream *s, const char *host, int64_t port, const char *trust) {
    return s->port == port && !strcmp(s->host, host) && !strcmp(s->trust, trust);
}

void hl_close_idle(const char *host, int64_t port, const char *trust) {
    pthread_mutex_lock(&lock);
    for (int i = count - 1; i >= 0; i--)
        if (matches(idle[i], host, port, trust)) destroy(take(i));
    pthread_mutex_unlock(&lock);
}

TlsOutbound hl_reuse(const char *host, int64_t port, const char *trust, const char *request) {
    Stream *s = NULL;
    pthread_mutex_lock(&lock);
    for (int i = count - 1; i >= 0; i--) {
        if (idle[i]->end <= now() || !clean(idle[i])) destroy(take(i));
        else if (!s && matches(idle[i], host, port, trust)) s = take(i);
    }
    pthread_mutex_unlock(&lock);
    if (!s) return NULL;
    s->request = strdup(request);
    if (!s->request) { destroy(s); return NULL; }
    s->reusable = false;
    s->sent = 0;
    return s;
}

void hl_outbound_drop(TlsOutbound handle) {
    Stream *s = handle;
    if (!s->reusable || s->sent != strlen(s->request) || !clean(s)) {
        destroy(s);
        return;
    }
    free(s->request);
    s->request = NULL;
    s->end = now() + 8;
    pthread_mutex_lock(&lock);
    if (count == 16) destroy(take(0));
    idle[count++] = s;
    pthread_mutex_unlock(&lock);
}
