#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"
#include "number.h"
#include "print.h"

/* Where every write goes: to stdout, to stderr, or into the text that a
   text in quotes with values in braces is made into. A struct with a
   method `text` is written by code of the program, which can make a text
   of its own and print, so each level is a text that is made or a stream
   again, and a write goes to the top level. */
enum { MATH_STDOUT, MATH_TEXT, MATH_STDERR };

typedef struct math_level {
    math_bytes bytes;
    int to;
} math_level;

static math_level *math_levels = nullptr;
static size_t math_depth = 0;
static size_t math_capacity = 0;

static void math_level_push(int to) {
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
}

static void math_emit(const char *bytes, size_t length) {
    int to = math_depth > 0 ? math_levels[math_depth - 1].to : MATH_STDOUT;
    if (to == MATH_TEXT) {
        math_add_bytes(&math_levels[math_depth - 1].bytes, bytes, length);
    } else {
        fwrite(bytes, 1, length, to == MATH_STDERR ? stderr : stdout);
    }
}

void math_print_c(const char *text) {
    math_emit(text, strlen(text));
}

void math_print_real(double value) {
    if (isnan(value)) {
        math_print_c("nan");
        return;
    }
    if (isinf(value)) {
        math_print_c(value > 0 ? "inf" : "-inf");
        return;
    }
    /* A zero can carry a minus, like the result of -1 * 0. In math a zero
       has no sign, so it prints as 0. */
    if (value == 0) {
        math_print_c("0");
        return;
    }
    /* 17 digits always read back as the same double. Fewer are tried first,
       so 0.1 prints as 0.1 and not as 0.10000000000000001. */
    char text[64] = {};
    int digits = 1;
    for (; digits < 17; digits++) {
        snprintf(text, sizeof text, "%.*e", digits - 1, value);
        if (strtod(text, nullptr) == value) {
            break;
        }
    }
    snprintf(text, sizeof text, "%.*e", digits - 1, value);
    int exponent = atoi(strchr(text, 'e') + 1);
    /* Plain %g would print 100 as 1e+02, so the exponent form is kept for
       very big and very small numbers only. */
    if (exponent >= -5 && exponent < 17) {
        int decimals = digits - 1 - exponent;
        snprintf(text, sizeof text, "%.*f", decimals > 0 ? decimals : 0, value);
    }
    math_print_c(text);
}

void math_print_real_line(double value) {
    math_print_real(value);
    math_emit("\n", 1);
}

/* An `F32`, which a value of Math holds as the double of the same value.
   It is written with the fewest digits that read back as the same float,
   so 0.1 prints as 0.1. */
void math_print_single(double value) {
    float single = (float)value;
    if (isnan(single) || isinf(single) || single == 0) {
        math_print_real(value);
        return;
    }
    char text[64] = {};
    int digits = 1;
    for (; digits < 9; digits++) {
        snprintf(text, sizeof text, "%.*e", digits - 1, (double)single);
        if (strtof(text, nullptr) == single) {
            break;
        }
    }
    snprintf(text, sizeof text, "%.*e", digits - 1, (double)single);
    int exponent = atoi(strchr(text, 'e') + 1);
    if (exponent >= -5 && exponent < 9) {
        int decimals = digits - 1 - exponent;
        snprintf(text, sizeof text, "%.*f", decimals > 0 ? decimals : 0, (double)single);
    }
    math_print_c(text);
}

/* Writes a whole number of 128 bits. With `is_signed` its top bit says
   it is below 0. */
void math_print_whole(uint64_t low, uint64_t high, int64_t is_signed) {
    math_wide value = ((math_wide)high << 64) | low;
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
    math_emit(text + at, sizeof text - at);
}

void math_print_int64(int64_t value) {
    math_print_whole((uint64_t)value, value < 0 ? UINT64_MAX : 0, 1);
}

void math_print_int64_line(int64_t value) {
    math_print_int64(value);
    math_emit("\n", 1);
}

void math_print_uint64(uint64_t value) {
    math_print_whole(value, 0, 0);
}

void math_print_uint64_line(uint64_t value) {
    math_print_uint64(value);
    math_emit("\n", 1);
}

void math_print_bool(bool value) {
    math_print_c(value ? "true" : "false");
}

void math_print_bool_line(bool value) {
    math_print_bool(value);
    math_emit("\n", 1);
}

void math_print_begin() {
    math_level_push(MATH_TEXT);
}

Text math_print_end() {
    math_level *level = &math_levels[--math_depth];
    return Text_new(level->bytes.bytes, (int64_t)level->bytes.length);
}

/* The writes go to stdout until math_print_resume. */
void math_print_pause() {
    math_level_push(MATH_STDOUT);
}

void math_print_resume() {
    math_depth--;
}

/* The writes go to stderr until math_print_error_end. What the program
   printed to stdout comes out first, so the 2 keep their order. */
void math_print_error_begin() {
    fflush(stdout);
    math_level_push(MATH_STDERR);
}

void math_print_error_end() {
    math_depth--;
}

/* A text as it is, with no quotes. */
void math_print_text(TextView text) {
    math_emit(text.bytes, (size_t)text.length);
}

/* A text in quotes, the way the source writes it. */
void math_print_quoted(TextView text) {
    math_emit("\"", 1);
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
        math_emit(text.bytes + start, (size_t)(at - start));
        math_emit(escape, 2);
        start = at + 1;
    }
    math_emit(text.bytes + start, (size_t)(text.length - start));
    math_emit("\"", 1);
}

