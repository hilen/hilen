#ifndef MATH_TEST_H
#define MATH_TEST_H

#include <stdint.h>

[[noreturn]] void math_expect_failed();
int64_t math_test_pick(int64_t count, int64_t argc, char **argv);

#endif
