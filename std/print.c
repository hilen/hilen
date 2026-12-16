#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"
#include "number.h"
#include "print.h"

enum { MATH_STDOUT, MATH_TEXT, MATH_STDERR };
enum { MATH_KEPT_BYTES = 65536 };

typedef struct math_level {
    math_bytes bytes;
    int to;
    size_t holds;
} math_level;

static math_level math_base = {};
static math_level *math_levels = nullptr;
static size_t math_depth = 0;
static size_t math_capacity = 0;
static char math_held[4096] = {};
static size_t math_held_length = 0;
static int math_held_to = MATH_STDOUT;

static math_level *math_top() {
    return math_depth > 0 ? &math_levels[math_depth - 1] : &math_base;
}

static void math_write(const char *bytes, size_t length, int to) {
    fwrite(bytes, 1, length, to == MATH_STDERR ? stderr : stdout);
}

static void math_held_flush() {
    if (math_held_length > 0) {
        math_write(math_held, math_held_length, math_held_to);
        math_held_length = 0;
    }
}

static void math_level_push(int to) {
    if (to != MATH_TEXT) {
        math_held_flush();
    }
    if (math_depth == math_capacity) {
        size_t capacity = math_capacity < 4 ? 4 : math_capacity * 2;
        math_level *grown = realloc(math_levels, capacity * sizeof *grown);
        if (grown == nullptr) {
            math_stop("out of memory");
        }
        memset(grown + math_capacity, 0, (capacity - math_capacity) * sizeof *grown);
        math_levels = grown;
        math_capacity = capacity;
    }
    math_level *level = &math_levels[math_depth++];
    level->to = to;
    level->bytes.length = 0;
    level->holds = 0;
}

static void math_level_pop() {
    math_level *level = &math_levels[--math_depth];
    if (level->to != MATH_TEXT) {
        math_held_flush();
    }
    if (level->bytes.capacity > MATH_KEPT_BYTES) {
        free(level->bytes.bytes);
        level->bytes = (math_bytes){};
    }
}

static void math_print_bytes(const char *bytes, size_t length) {
    math_level *level = math_top();
    if (level->to == MATH_TEXT) {
        math_add_bytes(&level->bytes, bytes, length);
        return;
    }
    if (level->holds == 0) {
        math_write(bytes, length, level->to);
        return;
    }
    if (math_held_length + length > sizeof math_held) {
        math_held_flush();
        if (length > sizeof math_held / 2) {
            math_write(bytes, length, level->to);
            return;
        }
    }
    memcpy(math_held + math_held_length, bytes, length);
    math_held_length += length;
    math_held_to = level->to;
}

void math_print_hold() {
    math_top()->holds++;
}

void math_print_release() {
    math_level *level = math_top();
    level->holds--;
    if (level->holds == 0) {
        math_held_flush();
    }
}

void math_print_c(const char *text) {
    math_print_bytes(text, strlen(text));
}

static const char math_pairs[] = "00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";

static char *math_uint64_text(char *end, uint64_t value) {
    while (value >= 100) {
        const char *pair = &math_pairs[(value % 100) * 2];
        value /= 100;
        *--end = pair[1];
        *--end = pair[0];
    }
    if (value >= 10) {
        *--end = math_pairs[value * 2 + 1];
        *--end = math_pairs[value * 2];
    } else {
        *--end = (char)('0' + value);
    }
    return end;
}

static char *math_int64_text(char *end, int64_t value) {
    char *at = math_uint64_text(end, value < 0 ? 0 - (uint64_t)value : (uint64_t)value);
    if (value < 0) {
        *--at = '-';
    }
    return at;
}

static size_t math_double_text(char *text, double value, bool single) {
    if (isnan(value)) {
        memcpy(text, "nan", 3);
        return 3;
    }
    if (isinf(value)) {
        memcpy(text, value > 0 ? "inf" : "-inf", value > 0 ? 3 : 4);
        return value > 0 ? 3 : 4;
    }
    if (value == 0) {
        text[0] = '0';
        return 1;
    }
    int most = single ? 9 : 17;
    if (fabs(value) < (single ? 1e9 : 1e17) && value == (double)(int64_t)value) {
        char *end = text + 64;
        char *at = math_int64_text(end, (int64_t)value);
        size_t length = (size_t)(end - at);
        memmove(text, at, length);
        return length;
    }
    math_decimal decimal = single ? math_shortest_float((float)value) : math_shortest(value);
    while (decimal.digits % 10 == 0) {
        decimal.digits /= 10;
        decimal.exponent++;
    }
    char digits[24] = {};
    char *first = math_uint64_text(digits + sizeof digits, decimal.digits);
    int count = (int)(digits + sizeof digits - first);
    int point = decimal.exponent + count - 1;
    size_t at = 0;
    if (value < 0) {
        text[at++] = '-';
    }
    if (point >= -5 && point < most) {
        if (point < 0) {
            text[at++] = '0';
            text[at++] = '.';
            for (int zero = point + 1; zero < 0; zero++) {
                text[at++] = '0';
            }
            memcpy(text + at, first, (size_t)count);
            at += (size_t)count;
        } else if (count > point + 1) {
            memcpy(text + at, first, (size_t)point + 1);
            at += (size_t)point + 1;
            text[at++] = '.';
            memcpy(text + at, first + point + 1, (size_t)(count - point - 1));
            at += (size_t)(count - point - 1);
        } else {
            memcpy(text + at, first, (size_t)count);
            at += (size_t)count;
            for (int zero = count; zero <= point; zero++) {
                text[at++] = '0';
            }
        }
        return at;
    }
    text[at++] = first[0];
    if (count > 1) {
        text[at++] = '.';
        memcpy(text + at, first + 1, (size_t)count - 1);
        at += (size_t)count - 1;
    }
    text[at++] = 'e';
    text[at++] = point < 0 ? '-' : '+';
    int size = point < 0 ? -point : point;
    if (size < 10) {
        text[at++] = '0';
    }
    char power[8] = {};
    char *power_first = math_uint64_text(power + sizeof power, (uint64_t)size);
    size_t power_length = (size_t)(power + sizeof power - power_first);
    memcpy(text + at, power_first, power_length);
    return at + power_length;
}

void math_print_double(double value) {
    char text[64] = {};
    math_print_bytes(text, math_double_text(text, value, false));
}

void math_print_double_line(double value) {
    char text[65] = {};
    size_t length = math_double_text(text, value, false);
    text[length] = '\n';
    math_print_bytes(text, length + 1);
}

void math_print_float(double value) {
    char text[64] = {};
    math_print_bytes(text, math_double_text(text, (double)(float)value, true));
}

void math_print_int128(uint64_t low, uint64_t high, int64_t is_signed) {
    math_uint128 value = ((math_uint128)high << 64) | low;
    char text[48] = {};
    size_t at = sizeof text;
    int negative = is_signed && (high >> 63) != 0;
    if (negative) {
        value = -value;
    }
    do {
        text[--at] = (char)('0' + (int)(value % 10));
        value /= 10;
    } while (value != 0);
    if (negative) {
        text[--at] = '-';
    }
    math_print_bytes(text + at, sizeof text - at);
}

void math_print_int64(int64_t value) {
    char text[24] = {};
    char *at = math_int64_text(text + sizeof text, value);
    math_print_bytes(at, (size_t)(text + sizeof text - at));
}

void math_print_int64_line(int64_t value) {
    char text[24] = {};
    text[23] = '\n';
    char *at = math_int64_text(text + 23, value);
    math_print_bytes(at, (size_t)(text + sizeof text - at));
}

void math_print_uint64(uint64_t value) {
    char text[24] = {};
    char *at = math_uint64_text(text + sizeof text, value);
    math_print_bytes(at, (size_t)(text + sizeof text - at));
}

void math_print_uint64_line(uint64_t value) {
    char text[24] = {};
    text[23] = '\n';
    char *at = math_uint64_text(text + 23, value);
    math_print_bytes(at, (size_t)(text + sizeof text - at));
}

void math_print_bool(bool value) {
    math_print_bytes(value ? "true" : "false", value ? 4 : 5);
}

void math_print_bool_line(bool value) {
    math_print_bytes(value ? "true\n" : "false\n", value ? 5 : 6);
}

void math_write_int8_at(void *ptr, const math_type *) {
    math_print_int64(*(int8_t *)ptr);
}

void math_write_int16_at(void *ptr, const math_type *) {
    math_print_int64(*(int16_t *)ptr);
}

void math_write_int32_at(void *ptr, const math_type *) {
    math_print_int64(*(int32_t *)ptr);
}

void math_write_int64_at(void *ptr, const math_type *) {
    math_print_int64(*(int64_t *)ptr);
}

void math_write_int128_at(void *ptr, const math_type *) {
    __int128 value = *(__int128 *)ptr;
    math_print_int128((uint64_t)value, (uint64_t)(value >> 64), 1);
}

void math_write_uint8_at(void *ptr, const math_type *) {
    math_print_uint64(*(uint8_t *)ptr);
}

void math_write_uint16_at(void *ptr, const math_type *) {
    math_print_uint64(*(uint16_t *)ptr);
}

void math_write_uint32_at(void *ptr, const math_type *) {
    math_print_uint64(*(uint32_t *)ptr);
}

void math_write_uint64_at(void *ptr, const math_type *) {
    math_print_uint64(*(uint64_t *)ptr);
}

void math_write_uint128_at(void *ptr, const math_type *) {
    math_uint128 value = *(math_uint128 *)ptr;
    math_print_int128((uint64_t)value, (uint64_t)(value >> 64), 0);
}

void math_write_double_at(void *ptr, const math_type *) {
    math_print_double(*(double *)ptr);
}

void math_write_float_at(void *ptr, const math_type *) {
    math_print_float(*(float *)ptr);
}

void math_write_bool_at(void *ptr, const math_type *) {
    math_print_bool(*(bool *)ptr);
}

void math_write_text_at(void *ptr, const math_type *) {
    math_print_quoted(((Text *)ptr)->view);
}

static void math_write_case(const char *name, void *value, math_on_element write,
                            const math_type *inner) {
    math_print_hold();
    math_print_c(name);
    write(value, inner);
    math_print_c(")");
    math_print_release();
}

void Option_write(Option option, math_on_element write, const math_type *inner) {
    if (option.tag == OPTION_SOME) {
        math_write_case("Some(", option.value, write, inner);
    } else {
        math_print_c("None");
    }
}

void Result_write(bool ok, void *value, math_on_element write, const math_type *inner) {
    if (!ok) {
        math_write_case("Err(", value, math_write_text_at, nullptr);
    } else if (write == nullptr) {
        math_print_c("Ok");
    } else {
        math_write_case("Ok(", value, write, inner);
    }
}

void math_print_begin() {
    math_level_push(MATH_TEXT);
}

Text math_print_end() {
    math_level *level = &math_levels[math_depth - 1];
    Text text = Text_new(level->bytes.bytes, (int64_t)level->bytes.length);
    math_level_pop();
    return text;
}

void math_print_pause() {
    math_level_push(MATH_STDOUT);
}

void math_print_resume() {
    math_level_pop();
}

void math_print_error_begin() {
    math_held_flush();
    fflush(stdout);
    math_level_push(MATH_STDERR);
}

void math_print_error_end() {
    math_level_pop();
}

void math_print_text(TextView text) {
    math_print_bytes(text.bytes, (size_t)text.length);
}

void math_print_quoted(TextView text) {
    math_print_bytes("\"", 1);
    int64_t start = 0;
    for (int64_t at = 0; at < text.length; at++) {
        const char *escape = nullptr;
        switch (text.bytes[at]) {
        case '"':
            escape = "\\\"";
            break;
        case '\\':
            escape = "\\\\";
            break;
        case '\n':
            escape = "\\n";
            break;
        case '\t':
            escape = "\\t";
            break;
        case '{':
            escape = "\\{";
            break;
        default:
            continue;
        }
        math_print_bytes(text.bytes + start, (size_t)(at - start));
        math_print_bytes(escape, 2);
        start = at + 1;
    }
    math_print_bytes(text.bytes + start, (size_t)(text.length - start));
    math_print_bytes("\"", 1);
}

static void math_print_values(const char *format, va_list values) {
    for (const char *at = strchr(format, '%'); at != nullptr; at = strchr(format, '%')) {
        if (at > format) {
            math_print_bytes(format, (size_t)(at - format));
        }
        switch (at[1]) {
        case 't':
            math_print_text(va_arg(values, TextView));
            break;
        case 'q':
            math_print_quoted(va_arg(values, TextView));
            break;
        case 's':
            math_print_c(va_arg(values, const char *));
            break;
        case 'd':
            math_print_int64(va_arg(values, int64_t));
            break;
        case 'u':
            math_print_uint64(va_arg(values, uint64_t));
            break;
        case 'D': {
            __int128 value = va_arg(values, __int128);
            math_print_int128((uint64_t)value, (uint64_t)(value >> 64), 1);
            break;
        }
        case 'U': {
            math_uint128 value = va_arg(values, math_uint128);
            math_print_int128((uint64_t)value, (uint64_t)(value >> 64), 0);
            break;
        }
        case 'f':
            math_print_double(va_arg(values, double));
            break;
        case 'F':
            math_print_float(va_arg(values, double));
            break;
        case 'b':
            math_print_bool(va_arg(values, int) != 0);
            break;
        case '%':
            math_print_bytes("%", 1);
            break;
        default:
            math_stop("a format of print has an unknown code");
        }
        format = at + 2;
    }
    math_print_bytes(format, strlen(format));
}

void math_printf(const char *format, ...) {
    va_list values = {};
    va_start(values, format);
    math_print_hold();
    math_print_values(format, values);
    math_print_release();
    va_end(values);
}

Text math_format(const char *format, ...) {
    math_print_begin();
    va_list values = {};
    va_start(values, format);
    math_print_values(format, values);
    va_end(values);
    return math_print_end();
}
