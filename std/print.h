#ifndef HILEN_PRINT_H
#define HILEN_PRINT_H

#include <stdint.h>

#include "array.h"
#include "option.h"
#include "text.h"

typedef struct hilen_decimal {
    uint64_t digits;
    int32_t exponent;
} hilen_decimal;

hilen_decimal hilen_shortest(double value);
hilen_decimal hilen_shortest_float(float value);
void hilen_print_worker_end();
void hilen_print_hold();
void hilen_print_release();
void hilen_print_c(const char *text);
typedef union HilenPart {
    TextView text;
    int64_t whole;
    uint64_t natural;
    __int128 wide;
    unsigned __int128 wide_natural;
    double real;
    int32_t truth;
} HilenPart;

void hilen_print_parts(const char *format, const HilenPart *parts, int64_t count);
Text hilen_format_parts(const char *format, const HilenPart *parts, int64_t count);
void hilen_print_text(TextView text);
void hilen_print_text_line(TextView text);
void hilen_print_quoted(TextView text);
void hilen_print_double(double value);
void hilen_print_double_line(double value);
void hilen_print_float(double value);
void hilen_print_int128(uint64_t low, uint64_t high, int64_t is_signed);
void hilen_print_int64(int64_t value);
void hilen_print_int64_line(int64_t value);
void hilen_print_uint64(uint64_t value);
void hilen_print_uint64_line(uint64_t value);
void hilen_print_bool(int32_t value);
void hilen_print_bool_line(int32_t value);
void Option_write(Option option, hilen_on_element write, const hilen_type *inner);
void Result_write(int32_t ok, void *value, hilen_on_element write, const hilen_type *inner);
void hilen_print_begin();
Text hilen_print_end();
void hilen_print_pause();
void hilen_print_resume();
void hilen_print_error_begin();
void hilen_print_error_end();

#endif
