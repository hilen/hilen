#ifndef MATH_SYSTEM_H
#define MATH_SYSTEM_H

#include <stdint.h>

#include "text.h"

[[noreturn]] void math_fail(const char *message);
[[noreturn]] void math_fail_text(TextView text);
void math_refuse_null(const void *address, const char *function);
Text math_env(TextView name);
Text math_read_line();
Text math_read_input();
void math_keep_args(int64_t argc, char **argv, int64_t skip);
Array math_args();
[[noreturn]] void math_exit(uint8_t code);

#endif
