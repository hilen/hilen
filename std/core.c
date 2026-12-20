#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "core.h"

void hl_write(int32_t stream, const char *bytes, size_t count) {
    fwrite(bytes, 1, count, stream == HILEN_STREAM_ERRORS ? stderr : stdout);
}

void hl_flush(int32_t stream) {
    fflush(stream == HILEN_STREAM_ERRORS ? stderr : stdout);
}

void hl_exit(int32_t code) {
    exit(code);
}

void hl_at_exit(void (*run)(void)) {
    atexit(run);
}

const char *hl_variable(const char *name) {
    return getenv(name);
}

double hl_parse_real(const char *bytes, size_t size) {
    char small[64] = {};
    char *text = size < sizeof small ? small : malloc(size + 1);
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

void *hl_alloc(size_t size) {
    return malloc(size);
}

void *hl_alloc_zero(size_t count, size_t size) {
    return calloc(count, size);
}

void *hl_resize(void *data, size_t size) {
    return realloc(data, size);
}

void hl_free(void *data) {
    free(data);
}
