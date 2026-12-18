#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"

_Atomic int64_t hilen_live = 0;

_Atomic int64_t hilen_clones = 0;

static void hilen_tell_live() {
    fprintf(stderr, "lists left: %lld\n", (long long)hilen_live);
}

static void hilen_tell_clones() {
    fprintf(stderr, "clones: %lld\n", (long long)hilen_clones);
}

__attribute__((constructor)) static void hilen_watch() {
    if (getenv("HILEN_LISTS") != nullptr) {
        atexit(hilen_tell_live);
    }
    if (getenv("HILEN_CLONES") != nullptr) {
        atexit(hilen_tell_clones);
    }
}

void hilen_stop(const char *message) {
    fflush(stdout);
    fprintf(stderr, "error: %s\n", message);
    exit(1);
}

void hilen_add_bytes(hilen_bytes *to, const char *bytes, size_t length) {
    if (to->length + length > to->capacity) {
        size_t capacity = to->capacity < 64 ? 64 : to->capacity;
        while (capacity < to->length + length) {
            capacity *= 2;
        }
        char *grown = realloc(to->bytes, capacity);
        if (grown == nullptr) {
            hilen_stop("out of memory");
        }
        to->bytes = grown;
        to->capacity = capacity;
    }
    if (length > 0) {
        memcpy(to->bytes + to->length, bytes, length);
    }
    to->length += length;
}
