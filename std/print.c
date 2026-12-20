#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "callbacks.h"
#include "core.h"
#include "memory.h"
#include "number.h"
#include "print.h"

enum { HILEN_STDOUT, HILEN_TEXT, HILEN_STDERR };
enum { HILEN_KEPT_BYTES = 65536 };

typedef struct hilen_level {
    hilen_bytes bytes;
    int to;
    size_t holds;
} hilen_level;

static thread_local hilen_level hilen_base = {};
static thread_local hilen_level *hilen_levels = nullptr;
static thread_local size_t hilen_depth = 0;
static thread_local size_t hilen_capacity = 0;
static thread_local char hilen_held[4096] = {};
static thread_local size_t hilen_held_length = 0;
static thread_local int hilen_held_to = HILEN_STDOUT;

static hilen_level *hilen_top() {
    return hilen_depth > 0 ? &hilen_levels[hilen_depth - 1] : &hilen_base;
}

static void hilen_write(const char *bytes, size_t length, int to) {
    hl_write(to == HILEN_STDERR ? HILEN_STREAM_ERRORS : HILEN_STREAM_OUTPUT, bytes, length);
}

static void hilen_held_flush() {
    if (hilen_held_length > 0) {
        hilen_write(hilen_held, hilen_held_length, hilen_held_to);
        hilen_held_length = 0;
    }
}

static void hilen_level_push(int to) {
    if (to != HILEN_TEXT) {
        hilen_held_flush();
    }
    if (hilen_depth == hilen_capacity) {
        size_t capacity = hilen_capacity < 4 ? 4 : hilen_capacity * 2;
        hilen_level *grown = realloc(hilen_levels, capacity * sizeof *grown);
        if (grown == nullptr) {
            hilen_stop("out of memory");
        }
        memset(grown + hilen_capacity, 0, (capacity - hilen_capacity) * sizeof *grown);
        hilen_levels = grown;
        hilen_capacity = capacity;
    }
    hilen_level *level = &hilen_levels[hilen_depth++];
    level->to = to;
    level->bytes.length = 0;
    level->holds = 0;
}

static void hilen_level_pop() {
    hilen_level *level = &hilen_levels[--hilen_depth];
    if (level->to != HILEN_TEXT) {
        hilen_held_flush();
    }
    if (level->bytes.capacity > HILEN_KEPT_BYTES) {
        free(level->bytes.bytes);
        level->bytes = (hilen_bytes){};
    }
}

static void hilen_print_bytes(const char *bytes, size_t length) {
    hilen_level *level = hilen_top();
    if (level->to == HILEN_TEXT) {
        hilen_add_bytes(&level->bytes, bytes, length);
        return;
    }
    if (level->holds == 0) {
        hilen_write(bytes, length, level->to);
        return;
    }
    if (hilen_held_length + length > sizeof hilen_held) {
        hilen_held_flush();
        if (length > sizeof hilen_held / 2) {
            hilen_write(bytes, length, level->to);
            return;
        }
    }
    memcpy(hilen_held + hilen_held_length, bytes, length);
    hilen_held_length += length;
    hilen_held_to = level->to;
}

HILEN_CALL void hilen_print_hold() {
    hilen_top()->holds++;
}

HILEN_CALL void hilen_print_release() {
    hilen_level *level = hilen_top();
    level->holds--;
    if (level->holds == 0) {
        hilen_held_flush();
    }
}

HILEN_CALL void hilen_print_c(const char *text) {
    hilen_print_bytes(text, strlen(text));
}

static const char hilen_pairs[] = "00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";

static char *hilen_uint64_text(char *end, uint64_t value) {
    while (value >= 100) {
        const char *pair = &hilen_pairs[(value % 100) * 2];
        value /= 100;
        *--end = pair[1];
        *--end = pair[0];
    }
    if (value >= 10) {
        *--end = hilen_pairs[value * 2 + 1];
        *--end = hilen_pairs[value * 2];
    } else {
        *--end = (char)('0' + value);
    }
    return end;
}

static char *hilen_int64_text(char *end, int64_t value) {
    char *at = hilen_uint64_text(end, value < 0 ? 0 - (uint64_t)value : (uint64_t)value);
    if (value < 0) {
        *--at = '-';
    }
    return at;
}

static size_t hilen_double_text(char *text, double value, bool single) {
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
        char *at = hilen_int64_text(end, (int64_t)value);
        size_t length = (size_t)(end - at);
        memmove(text, at, length);
        return length;
    }
    hilen_decimal decimal = single ? hilen_shortest_float((float)value) : hilen_shortest(value);
    while (decimal.digits % 10 == 0) {
        decimal.digits /= 10;
        decimal.exponent++;
    }
    char digits[24] = {};
    char *first = hilen_uint64_text(digits + sizeof digits, decimal.digits);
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
    char *power_first = hilen_uint64_text(power + sizeof power, (uint64_t)size);
    size_t power_length = (size_t)(power + sizeof power - power_first);
    memcpy(text + at, power_first, power_length);
    return at + power_length;
}

HILEN_CALL void hilen_print_double(double value) {
    char text[64] = {};
    hilen_print_bytes(text, hilen_double_text(text, value, false));
}

HILEN_CALL void hilen_print_double_line(double value) {
    char text[65] = {};
    size_t length = hilen_double_text(text, value, false);
    text[length] = '\n';
    hilen_print_bytes(text, length + 1);
}

HILEN_CALL void hilen_print_float(double value) {
    char text[64] = {};
    hilen_print_bytes(text, hilen_double_text(text, (double)(float)value, true));
}

HILEN_CALL void hilen_print_int128(uint64_t low, uint64_t high, int64_t is_signed) {
    hilen_uint128 value = ((hilen_uint128)high << 64) | low;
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
    hilen_print_bytes(text + at, sizeof text - at);
}

HILEN_CALL void hilen_print_int64(int64_t value) {
    char text[24] = {};
    char *at = hilen_int64_text(text + sizeof text, value);
    hilen_print_bytes(at, (size_t)(text + sizeof text - at));
}

HILEN_CALL void hilen_print_int64_line(int64_t value) {
    char text[24] = {};
    text[23] = '\n';
    char *at = hilen_int64_text(text + 23, value);
    hilen_print_bytes(at, (size_t)(text + sizeof text - at));
}

HILEN_CALL void hilen_print_uint64(uint64_t value) {
    char text[24] = {};
    char *at = hilen_uint64_text(text + sizeof text, value);
    hilen_print_bytes(at, (size_t)(text + sizeof text - at));
}

HILEN_CALL void hilen_print_uint64_line(uint64_t value) {
    char text[24] = {};
    text[23] = '\n';
    char *at = hilen_uint64_text(text + 23, value);
    hilen_print_bytes(at, (size_t)(text + sizeof text - at));
}

HILEN_CALL void hilen_print_bool(int32_t value) {
    hilen_print_bytes(value ? "true" : "false", value ? 4 : 5);
}

HILEN_CALL void hilen_print_bool_line(int32_t value) {
    hilen_print_bytes(value ? "true\n" : "false\n", value ? 5 : 6);
}

static void hilen_write_case(const char *name, void *value, hilen_on_element write,
                            const hilen_type *inner) {
    hilen_print_hold();
    hilen_print_c(name);
    write(value, inner);
    hilen_print_c(")");
    hilen_print_release();
}

HILEN_CALL void Option_write(Option option, hilen_on_element write, const hilen_type *inner) {
    if (option.tag == OPTION_SOME) {
        hilen_write_case("Some(", option.value, write, inner);
    } else {
        hilen_print_c("None");
    }
}

HILEN_CALL void Result_write(int32_t ok, void *value, hilen_on_element write, const hilen_type *inner) {
    if (!ok) {
        hilen_write_case("Err(", value, hilen_write_text_callback, nullptr);
    } else if (write == nullptr) {
        hilen_print_c("Ok");
    } else {
        hilen_write_case("Ok(", value, write, inner);
    }
}

HILEN_CALL void hilen_print_begin() {
    hilen_level_push(HILEN_TEXT);
}

HILEN_CALL Text hilen_print_end() {
    hilen_level *level = &hilen_levels[hilen_depth - 1];
    Text text = Text_new(level->bytes.bytes, (int64_t)level->bytes.length);
    hilen_level_pop();
    return text;
}

HILEN_CALL void hilen_print_pause() {
    hilen_level_push(HILEN_STDOUT);
}

HILEN_CALL void hilen_print_resume() {
    hilen_level_pop();
}

HILEN_CALL void hilen_print_error_begin() {
    hilen_held_flush();
    hl_flush(HILEN_STREAM_OUTPUT);
    hilen_level_push(HILEN_STDERR);
}

HILEN_CALL void hilen_print_error_end() {
    hilen_level_pop();
}

HILEN_CALL void hilen_print_text(TextView text) {
    hilen_print_bytes(text.bytes, (size_t)text.length);
}

HILEN_CALL void hilen_print_text_line(TextView text) {
    hilen_print_hold();
    hilen_print_bytes(text.bytes, (size_t)text.length);
    hilen_print_bytes("\n", 1);
    hilen_print_release();
}

HILEN_CALL void hilen_print_quoted(TextView text) {
    hilen_print_bytes("\"", 1);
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
        hilen_print_bytes(text.bytes + start, (size_t)(at - start));
        hilen_print_bytes(escape, 2);
        start = at + 1;
    }
    hilen_print_bytes(text.bytes + start, (size_t)(text.length - start));
    hilen_print_bytes("\"", 1);
}

static void hilen_print_values(const char *format, const HilenPart *parts, int64_t count) {
    int64_t used = 0;
    for (const char *at = strchr(format, '%'); at != nullptr; at = strchr(format, '%')) {
        if (at > format) {
            hilen_print_bytes(format, (size_t)(at - format));
        }
        if (at[1] != '%' && used == count) {
            hilen_stop("a format of print has more codes than values");
        }
        switch (at[1]) {
        case 't':
            hilen_print_text(parts[used++].text);
            break;
        case 'q':
            hilen_print_quoted(parts[used++].text);
            break;
        case 'd':
            hilen_print_int64(parts[used++].whole);
            break;
        case 'u':
            hilen_print_uint64(parts[used++].natural);
            break;
        case 'D': {
            __int128 value = parts[used++].wide;
            hilen_print_int128((uint64_t)value, (uint64_t)(value >> 64), 1);
            break;
        }
        case 'U': {
            hilen_uint128 value = parts[used++].wide_natural;
            hilen_print_int128((uint64_t)value, (uint64_t)(value >> 64), 0);
            break;
        }
        case 'f':
            hilen_print_double(parts[used++].real);
            break;
        case 'F':
            hilen_print_float(parts[used++].real);
            break;
        case 'b':
            hilen_print_bool(parts[used++].truth != 0);
            break;
        case '%':
            hilen_print_bytes("%", 1);
            break;
        default:
            hilen_stop("a format of print has an unknown code");
        }
        format = at + 2;
    }
    hilen_print_bytes(format, strlen(format));
}

HILEN_CALL void hilen_print_parts(const char *format, const HilenPart *parts, int64_t count) {
    hilen_print_hold();
    hilen_print_values(format, parts, count);
    hilen_print_release();
}

HILEN_CALL Text hilen_format_parts(const char *format, const HilenPart *parts, int64_t count) {
    hilen_print_begin();
    hilen_print_values(format, parts, count);
    return hilen_print_end();
}

HILEN_CALL void hilen_print_worker_end() {
    hilen_held_flush();
    for (size_t i = 0; i < hilen_capacity; i++) {
        free(hilen_levels[i].bytes.bytes);
    }
    free(hilen_levels);
}
