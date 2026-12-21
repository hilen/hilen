#include <stdint.h>
#include <sys/resource.h>

static int32_t deny_entropy_file(void) {
    struct rlimit limit;
    if (getrlimit(RLIMIT_NOFILE, &limit)) return -1;
    limit.rlim_cur = 0;
    return setrlimit(RLIMIT_NOFILE, &limit);
}
