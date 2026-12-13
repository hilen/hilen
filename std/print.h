#ifndef MATH_PRINT_H
#define MATH_PRINT_H

#include <stdint.h>

#include "text.h"

void math_print_c(const char *text);
void math_print_text(const Text *text);
void math_print_quoted(const Text *text);
void math_print_real(double value);
void math_print_real_line(double value);
void math_print_single(double value);
void math_print_whole(uint64_t low, uint64_t high, int64_t is_signed);
void math_print_begin(void);
Text *math_print_end(void);
void math_print_pause(void);
void math_print_resume(void);
void math_print_error_begin(void);
void math_print_error_end(void);

#endif
