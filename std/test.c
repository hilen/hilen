#include <errno.h>
#include <stdlib.h>

#include "memory.h"
#include "test.h"

/* Ends the program after the message of a failed `expect`, which went to
   stderr. */
void math_expect_failed(void) {
    exit(1);
}

/* The number of the test that a test program runs, from its first
   argument. With no argument it gives -1, and the program lists the
   names of its `count` tests. */
int64_t math_test_pick(int64_t count, int64_t argc, char **argv) {
    if (argc < 2) {
        return -1;
    }
    char *end = NULL;
    errno = 0;
    long long number = strtoll(argv[1], &end, 10);
    if (errno != 0 || end == argv[1] || *end != 0 || number < 0 || number >= count) {
        math_stop("a test program takes the number of 1 of its tests");
    }
    return (int64_t)number;
}

