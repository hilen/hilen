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
void math_print_int64(int64_t value);
void math_print_int64_line(int64_t value);
void math_print_uint64(uint64_t value);
void math_print_uint64_line(uint64_t value);
void math_print_bool(bool value);
void math_print_bool_line(bool value);
void math_print_begin();
Text *math_print_end();
void math_print_pause();
void math_print_resume();
void math_print_error_begin();
void math_print_error_end();

#endif
