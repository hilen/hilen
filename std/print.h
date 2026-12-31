#ifndef HILEN_PRINT_H
#define HILEN_PRINT_H

#include "abi.h"
#include <stdint.h>

#include "array.h"
#include "option.h"
#include "text.h"

typedef struct hilen_decimal {
    uint64_t digits;
    int32_t exponent;
} hilen_decimal;

HILEN_CALL hilen_decimal hilen_shortest(double value);
HILEN_CALL hilen_decimal hilen_shortest_float(float value);
HILEN_CALL void hilen_print_worker_end();
HILEN_CALL void hilen_print_hold();
HILEN_CALL void hilen_print_release();
HILEN_CALL void hilen_print_bytes(const char* bytes, size_t length);
HILEN_CALL void hilen_print_c(const char* text);
typedef union HilenPart {
    TextView text;
    int64_t whole;
    uint64_t natural;
    __int128 wide;
    unsigned __int128 wide_natural;
    double real;
    int32_t truth;
} HilenPart;

HILEN_CALL void hilen_print_parts(const char* format, const HilenPart* parts, int64_t count);
HILEN_CALL Text hilen_format_parts(const char* format, const HilenPart* parts, int64_t count);
HILEN_CALL void hilen_print_text(TextView text);
HILEN_CALL void hilen_print_text_line(TextView text);
HILEN_CALL void hilen_print_quoted(TextView text);
HILEN_CALL void hilen_print_double(double value);
HILEN_CALL void hilen_print_double_line(double value);
HILEN_CALL void hilen_print_float(double value);
HILEN_CALL void hilen_print_int128(uint64_t low, uint64_t high, int64_t is_signed);
HILEN_CALL void hilen_print_int64(int64_t value);
HILEN_CALL void hilen_print_int64_line(int64_t value);
HILEN_CALL void hilen_print_uint64(uint64_t value);
HILEN_CALL void hilen_print_uint64_line(uint64_t value);
HILEN_CALL void hilen_print_bool(int32_t value);
HILEN_CALL void hilen_print_bool_line(int32_t value);
HILEN_CALL void Option_write(Option option, hilen_on_element write, const hilen_type* inner);
HILEN_CALL void Result_write(int32_t ok, void* value, hilen_on_element write, const hilen_type* inner);
HILEN_CALL void hilen_print_begin();
HILEN_CALL Text hilen_print_end();
HILEN_CALL void hilen_print_pause();
HILEN_CALL void hilen_print_resume();
HILEN_CALL void hilen_print_error_begin();
HILEN_CALL void hilen_print_error_end();

#endif
