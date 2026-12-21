#include <winsock2.h>

#include "hilen_net.h"
#include "thread.h"
#include "time.h"

static int32_t wait_socket(int fd, bool writing, double seconds, HilenSocket *listener) {
    double end = hilen_clock() + seconds;
    struct pollfd item = { .fd = fd, .events = writing ? POLLOUT : POLLIN };
    for (;;) {
        if ((listener && listener->stopped) || hilen_task_cancelled()) return -1;
        double left = end - hilen_clock();
        if (left <= 0) return 0;
        int ms = __builtin_isinf(left) && !hilen_task_running() && !listener ? -1 :
                 left > 0.01 ? 10 : (int)(left * 1000) + 1;
        int ready = WSAPoll(&item, 1, ms);
        if (ready > 0) return (item.revents & POLLNVAL) ? -1 : 1;
        if (ready < 0 && WSAGetLastError() != WSAEINTR) return -1;
    }
}

HILEN_CALL int32_t hilen_net_wait(int32_t fd, int32_t writing, double seconds) {
    return wait_socket(fd, writing, seconds, NULL);
}

HILEN_CALL int32_t tcp_wait_accept(HilenSocket *listener, double seconds) {
    return wait_socket(listener->fd, false, seconds, listener);
}

HILEN_CALL void tcp_wake_acceptors(HilenSocket *listener) {
    (void)listener;
    hilen_task_notify();
}
