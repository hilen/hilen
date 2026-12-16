#ifndef HILEN_TEST_H
#define HILEN_TEST_H

#include <stdint.h>

[[noreturn]] void hilen_expect_failed();
int64_t hilen_pick_test(int64_t count, int64_t argc, char **argv);

#endif
