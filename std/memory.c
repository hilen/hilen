#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"

_Atomic int64_t math_live = 0;

_Atomic int64_t math_clones = 0;

static void math_tell_live() {
    fprintf(stderr, "lists left: %lld\n", (long long)math_live);
}

static void math_tell_clones() {
    fprintf(stderr, "clones: %lld\n", (long long)math_clones);
}

__attribute__((constructor)) static void math_watch() {
    if (getenv("MATH_LISTS") != nullptr) {
        atexit(math_tell_live);
    }
    if (getenv("MATH_CLONES") != nullptr) {
        atexit(math_tell_clones);
    }
}

void math_stop(const char *message) {
    fflush(stdout);
    fprintf(stderr, "error: %s\n", message);
    exit(1);
}

void math_add_bytes(math_bytes *to, const char *bytes, size_t length) {
    if (to->length + length > to->capacity) {
        size_t capacity = to->capacity < 64 ? 64 : to->capacity;
        while (capacity < to->length + length) {
            capacity *= 2;
        }
        char *grown = realloc(to->bytes, capacity);
        if (grown == nullptr) {
            math_stop("out of memory");
        }
        to->bytes = grown;
        to->capacity = capacity;
    }
    if (length > 0) {
        memcpy(to->bytes + to->length, bytes, length);
    }
    to->length += length;
}
