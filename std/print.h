#ifndef MATH_PRINT_H
#define MATH_PRINT_H

#include <stdint.h>

#include "array.h"
#include "option.h"
#include "text.h"

typedef struct math_decimal {
    uint64_t digits;
    int32_t exponent;
} math_decimal;

math_decimal math_shortest(double value);
math_decimal math_shortest_float(float value);
void math_print_hold();
void math_print_release();
void math_print_c(const char *text);
void math_printf(const char *format, ...);
Text math_format(const char *format, ...);
void math_print_text(TextView text);
void math_print_quoted(TextView text);
void math_print_double(double value);
void math_print_double_line(double value);
void math_print_float(double value);
void math_print_int128(uint64_t low, uint64_t high, int64_t is_signed);
void math_print_int64(int64_t value);
void math_print_int64_line(int64_t value);
void math_print_uint64(uint64_t value);
void math_print_uint64_line(uint64_t value);
void math_print_bool(bool value);
void math_print_bool_line(bool value);
/* A value at an address written the way `print` writes it inside a
   value, for the table of a list of it. */
void math_write_int8_at(void *ptr, const math_type *inner);
void math_write_int16_at(void *ptr, const math_type *inner);
void math_write_int32_at(void *ptr, const math_type *inner);
void math_write_int64_at(void *ptr, const math_type *inner);
void math_write_int128_at(void *ptr, const math_type *inner);
void math_write_uint8_at(void *ptr, const math_type *inner);
void math_write_uint16_at(void *ptr, const math_type *inner);
void math_write_uint32_at(void *ptr, const math_type *inner);
void math_write_uint64_at(void *ptr, const math_type *inner);
void math_write_uint128_at(void *ptr, const math_type *inner);
void math_write_double_at(void *ptr, const math_type *inner);
void math_write_float_at(void *ptr, const math_type *inner);
void math_write_bool_at(void *ptr, const math_type *inner);
void math_write_text_at(void *ptr, const math_type *inner);
void Option_write(Option option, math_on_element write, const math_type *inner);
void Result_write(bool ok, void *value, math_on_element write, const math_type *inner);
void math_print_begin();
Text math_print_end();
void math_print_pause();
void math_print_resume();
void math_print_error_begin();
void math_print_error_end();

#endif
