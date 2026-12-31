#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "core.h"

#ifndef HILEN_MOBILE
HILEN_CALL void hl_write(int32_t stream, const char* bytes, size_t count) {
    fwrite(bytes, 1, count, stream == HILEN_STREAM_ERRORS ? stderr : stdout);
}

HILEN_CALL void hl_flush(int32_t stream) {
    fflush(stream == HILEN_STREAM_ERRORS ? stderr : stdout);
}
#endif

HILEN_CALL void hl_exit(int32_t code) {
    exit(code);
}

#ifdef _WIN32
static HilenExitHandler report_memory = nullptr;

static void report_at_exit(void) {
    report_memory();
}
#endif

HILEN_CALL void hl_at_exit(HilenExitHandler run) {
#ifdef _WIN32
    report_memory = run;
    atexit(report_at_exit);
#else
    atexit(run);
#endif
}

HILEN_CALL const char* hl_variable(const char* name) {
    return getenv(name);
}

HILEN_CALL int64_t hl_parse_i64(const char* text) {
    return strtoll(text, nullptr, 10);
}

HILEN_CALL double hl_decimal64(const char* text) {
    return strtod(text, nullptr);
}

HILEN_CALL float hl_decimal32(const char* text) {
    return strtof(text, nullptr);
}

HILEN_CALL double hl_parse_real(const char* bytes, size_t size) {
    char small[64] = {};
    char* text = size < sizeof small ? small : malloc(size + 1);
    if (!text) {
        fputs("error: out of memory\n", stderr);
        exit(1);
    }
    memcpy(text, bytes, size);
    text[size] = 0;
    double value = strtod(text, NULL);
    if (text != small) free(text);
    return value;
}

HILEN_CALL void hl_wide_divide(const unsigned __int128* left, const unsigned __int128* right,
                    unsigned __int128* out, int32_t remainder) {
    *out = remainder ? *left % *right : *left / *right;
}

HILEN_CALL void hl_wide_from_real(double magnitude, unsigned __int128* out) {
    *out = (unsigned __int128)magnitude;
}

HILEN_CALL size_t hl_wide_digits(char* end, const unsigned __int128* value) {
    unsigned __int128 magnitude = *value;
    char* at = end;
    do {
        *--at = (char)('0' + magnitude % 10);
        magnitude /= 10;
    } while (magnitude);
    return (size_t)(end - at);
}

HILEN_CALL void* hl_alloc(size_t size) {
    return malloc(size);
}

HILEN_CALL void* hl_alloc_zero(size_t count, size_t size) {
    return calloc(count, size);
}

HILEN_CALL void* hl_resize(void* data, size_t size) {
    return realloc(data, size);
}

HILEN_CALL void hl_free(void* data) {
    free(data);
}
