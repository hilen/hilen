#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE
#include "hilen_net.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static thread_local int failure = 0;

static HilenSocket *failed(int fd) {
    failure = errno;
    if (fd >= 0) close(fd);
    return nullptr;
}

static bool configure(int fd) {
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) < 0 || fcntl(fd, F_SETFL, O_NONBLOCK) < 0)
        return false;
#ifdef SO_NOSIGPIPE
    int yes = 1;
    if (setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes) < 0) return false;
#endif
    return true;
}

static HilenSocket *owned(int fd) {
    HilenSocket *s = malloc(sizeof *s);
    if (!s) return failed(fd);
    s->refs = 1;
    s->stopped = false;
    s->fd = fd;
    return s;
}

HilenSocket *tcp_open(const char *address, int64_t port, bool server) {
    struct sockaddr_in addr = { .sin_family = AF_INET };
    if (port < 0 || port > 65535 || inet_pton(AF_INET, address, &addr.sin_addr) != 1) {
        errno = EINVAL;
        return failed(-1);
    }
    addr.sin_port = htons((uint16_t)port);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0 || !configure(fd)) return failed(fd);
    if (server) {
        int yes = 1;
        if (setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes) < 0 ||
            bind(fd, (struct sockaddr *)&addr, sizeof addr) < 0 || listen(fd, 128) < 0)
            return failed(fd);
    } else if (connect(fd, (struct sockaddr *)&addr, sizeof addr) < 0 && errno != EINPROGRESS) {
        return failed(fd);
    }
    return owned(fd);
}

HilenSocket *tcp_take(HilenSocket *listener) {
    if (listener->stopped) {
        failure = ECANCELED;
        return nullptr;
    }
    int fd = accept(listener->fd, nullptr, nullptr);
    if (fd < 0 || !configure(fd)) return failed(fd);
    return owned(fd);
}

bool tcp_stopped(HilenSocket *s) { return s->stopped; }

void tcp_cancel(HilenSocket *s) {
    s->stopped = true;
    shutdown(s->fd, SHUT_RDWR);
}

void tcp_stop(HilenSocket *s) {
    if (atomic_exchange(&s->stopped, true)) return;
    tcp_wake_acceptors(s);
    // A listening socket on macOS need not wake on shutdown.
    struct sockaddr_in addr = {};
    socklen_t len = sizeof addr;
    if (getsockname(s->fd, (struct sockaddr *)&addr, &len) == 0) {
        if (addr.sin_addr.s_addr == INADDR_ANY) addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        int fd = socket(AF_INET, SOCK_STREAM, 0);
        if (fd >= 0) {
            if (configure(fd)) connect(fd, (struct sockaddr *)&addr, len);
            close(fd);
        }
    }
    shutdown(s->fd, SHUT_RDWR);
}

void tcp_retain(HilenSocket *s) { atomic_fetch_add(&s->refs, 1); }
void tcp_release(HilenSocket *s) {
    if (atomic_fetch_sub(&s->refs, 1) == 1) {
        close(s->fd);
        free(s);
    }
}
int32_t tcp_fd(HilenSocket *s) { return s->fd; }

int64_t tcp_port(HilenSocket *s) {
    struct sockaddr_in addr = {};
    socklen_t len = sizeof addr;
    if (getsockname(s->fd, (struct sockaddr *)&addr, &len) < 0) {
        failure = errno;
        return -1;
    }
    return ntohs(addr.sin_port);
}

int64_t tcp_ready(HilenSocket *s) {
    struct pollfd p = { .fd = s->fd, .events = POLLOUT };
    int ready = poll(&p, 1, 0);
    if (ready == 0 || (ready < 0 && errno == EINTR)) return 0;
    int error = 0;
    socklen_t len = sizeof error;
    if (ready < 0 || getsockopt(s->fd, SOL_SOCKET, SO_ERROR, &error, &len) < 0)
        error = errno;
    failure = error;
    return error ? -1 : 1;
}

Text hilen_tcp_error(void) {
    if (failure == EAGAIN || failure == EWOULDBLOCK || failure == EINTR) return Text_of_c("");
    return Text_of_c(strerror(failure));
}

Result_Text hilen_tcp_receive(int32_t fd) {
    char bytes[16384] = {};
    ssize_t n = recv(fd, bytes, sizeof bytes, 0);
    if (n >= 0) return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_new(bytes, n) } };
    failure = errno;
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { hilen_tcp_error() } };
}

int64_t hilen_tcp_send(int32_t fd, TextView data, int64_t offset) {
    if (offset < 0 || offset >= data.length) {
        failure = EINVAL;
        return -1;
    }
    ssize_t n = send(fd, data.bytes + offset, (size_t)(data.length - offset), MSG_NOSIGNAL);
    if (n < 0) failure = errno;
    return n;
}

int64_t tcp_read_buffer(int32_t fd, uint8_t *data, size_t count) {
    if (!count) return 0;
    ssize_t n = recv(fd, data, count, 0);
    if (n < 0) failure = errno;
    return n;
}

int64_t tcp_send_buffer(int32_t fd, const uint8_t *data, size_t count, int64_t offset) {
    return hilen_tcp_send(fd, (TextView){.bytes = (const char *)data, .length = (int64_t)count}, offset);
}
