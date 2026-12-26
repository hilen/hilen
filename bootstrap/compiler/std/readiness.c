#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/epoll.h>
#else
#include <sys/event.h>
#endif

#include "hilen_net.h"
#include "thread.h"
#include "time.h"

typedef struct Watch {
    uint64_t id;
    HilenSocket *listener;
    _Atomic uint64_t ready;
    struct Watch *next;
} Watch;

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_once_t once = PTHREAD_ONCE_INIT;
static int queue = -1;
static uint64_t sequence = 0;
static Watch *watches = nullptr;

static void *dispatch(void *unused) {
    (void)unused;
    for (;;) {
#ifdef __linux__
        struct epoll_event events[64] = {};
        int count = epoll_wait(queue, events, 64, -1);
#else
        struct kevent events[64] = {};
        int count = kevent(queue, nullptr, 0, events, 64, nullptr);
#endif
        if (count < 0 && errno == EINTR) continue;
        pthread_mutex_lock(&lock);
        if (count < 0) {
            for (Watch *w = watches; w; w = w->next) w->ready = 2;
            close(queue);
            queue = -1;
        }
        for (int i = 0; i < count; ++i) {
#ifdef __linux__
            uint64_t id = events[i].data.u64;
#else
            uint64_t id = (uintptr_t)events[i].udata;
#endif
            // A queued event can outlive a cancelled wait and its file descriptor.
            for (Watch *w = watches; w; w = w->next) {
                if (w->id == id) {
                    w->ready = 1;
                    break;
                }
            }
        }
        pthread_mutex_unlock(&lock);
        hilen_task_notify();
        if (count < 0) return nullptr;
    }
}

static void start(void) {
#ifdef __linux__
    queue = epoll_create1(EPOLL_CLOEXEC);
#else
    queue = kqueue();
    if (queue >= 0) fcntl(queue, F_SETFD, FD_CLOEXEC);
#endif
    if (queue < 0) return;
    pthread_t thread = {};
    if (pthread_create(&thread, nullptr, dispatch, nullptr) == 0) {
        pthread_detach(thread);
    } else {
        close(queue);
        queue = -1;
    }
}

static bool subscribe(int fd, bool writing, uint64_t id) {
#ifdef __linux__
    struct epoll_event change = {
        .events = (writing ? EPOLLOUT : EPOLLIN) | EPOLLONESHOT,
        .data.u64 = id,
    };
    return epoll_ctl(queue, EPOLL_CTL_ADD, fd, &change) == 0;
#else
    struct kevent change = {};
    EV_SET(&change, fd, writing ? EVFILT_WRITE : EVFILT_READ, EV_ADD | EV_ONESHOT,
           0, 0, (void *)(uintptr_t)id);
    return kevent(queue, &change, 1, nullptr, 0, nullptr) == 0;
#endif
}

void tcp_wake_acceptors(HilenSocket *listener) {
    pthread_mutex_lock(&lock);
    for (Watch *w = watches; w; w = w->next) {
        if (w->listener == listener) w->ready = 2;
    }
    pthread_mutex_unlock(&lock);
    hilen_task_notify();
}

static int32_t wait_for(int32_t fd, bool writing, double seconds, HilenSocket *listener) {
    if (fd < 0) return -1;
    if (!(seconds > 0)) return 0;
    double end = hilen_clock() + seconds;
    if (!hilen_task_running()) {
        struct pollfd item = { .fd = fd, .events = writing ? POLLOUT : POLLIN };
        for (;;) {
            double left = end - hilen_clock();
            if (left <= 0) return 0;
            int ms = __builtin_isinf(left) ? -1 : left > 3600 ? 3600000 : (int)(left * 1000) + 1;
            int n = poll(&item, 1, ms);
            if (n > 0) return (item.revents & POLLNVAL) ? -1 : 1;
            if (n < 0 && errno != EINTR) return -1;
        }
    }
    pthread_once(&once, start);
    // Each concurrent waiter needs its own one-shot registration.
    int copy = fcntl(fd, F_DUPFD_CLOEXEC, 0);
    if (copy < 0) return -1;
    pthread_mutex_lock(&lock);
    Watch watch = { .id = ++sequence, .listener = listener, .next = watches };
    if ((listener && listener->stopped) || queue < 0 || !subscribe(copy, writing, watch.id)) {
        pthread_mutex_unlock(&lock);
        close(copy);
        return -1;
    }
    watches = &watch;
    pthread_mutex_unlock(&lock);
    if (__builtin_isinf(end)) hilen_task_park(&watch.ready, 0, true);
    else hilen_task_park_until(&watch.ready, end);
    pthread_mutex_lock(&lock);
    Watch **link = &watches;
    while (*link != &watch) link = &(*link)->next;
    *link = watch.next;
#ifdef __linux__
    if (queue >= 0) epoll_ctl(queue, EPOLL_CTL_DEL, copy, nullptr);
#endif
    close(copy);
    pthread_mutex_unlock(&lock);
    if (hilen_task_cancelled() || watch.ready == 2) return -1;
    return watch.ready ? 1 : 0;
}

int32_t hilen_net_wait(int32_t fd, int32_t writing, double seconds) {
    return wait_for(fd, writing, seconds, nullptr);
}

int32_t tcp_wait_accept(HilenSocket *s, double seconds) {
    return wait_for(s->fd, false, seconds, s);
}
