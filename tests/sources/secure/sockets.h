#include <stdint.h>
#include <sys/socket.h>
#include <sys/resource.h>

static int32_t open_sockets(void) {
    struct rlimit limit;
    if (getrlimit(RLIMIT_NOFILE, &limit)) return -1;
    int32_t count = 0;
    for (int fd = 0; fd < 4096 && fd < limit.rlim_cur; fd++) {
        int type;
        socklen_t size = sizeof type;
        if (!getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &size)) count++;
    }
    return count;
}
