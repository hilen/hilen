#include <errno.h>
#include <stdlib.h>

#include "memory.h"
#include "test.h"

void hilen_expect_failed() {
    exit(1);
}

int64_t hilen_pick_test(int64_t count, int64_t argc, char **argv) {
    if (argc < 2) {
        return -1;
    }
    char *end = nullptr;
    errno = 0;
    long long number = strtoll(argv[1], &end, 10);
    if (errno != 0 || end == argv[1] || *end != 0 || number < 0 || number >= count) {
        hilen_stop("a test program takes the number of 1 of its tests");
    }
    return (int64_t)number;
}
