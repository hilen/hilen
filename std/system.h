#ifndef MATH_SYSTEM_H
#define MATH_SYSTEM_H

#include <stdint.h>

#include "text.h"

void math_fail(const char *message);
void math_fail_text(const Text *text);
Text *math_env(const Text *name);
Text *math_read_line(void);
Text *math_read_input(void);
void math_keep_args(int64_t argc, char **argv, int64_t skip);
Array *math_args(void);
void math_exit(uint8_t code);

#endif
