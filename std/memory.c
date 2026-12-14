#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"

/* How many blocks of texts, lists, function values and heaps are not
   freed yet. With the variable MATH_LISTS set, a program tells it when it
   ends, so a test can see that every one was freed. */
int64_t math_live = 0;

/* The bytes of the blocks of values now, and the most it held at
   once. With the variable MATH_BYTES set, a program tells the most when it
   ends, so a test can see how much memory its values take. */
static int64_t math_held = 0;
static int64_t math_peak = 0;

/* How many texts, lists and function values `clone()` copied. With the
   variable MATH_CLONES set, a program tells it when it ends, so a test can
   see that no copy runs that the code does not write. */
int64_t math_clones = 0;

static void math_tell_live() {
    fprintf(stderr, "lists left: %lld\n", (long long)math_live);
}

static void math_tell_bytes() {
    fprintf(stderr, "most bytes: %lld\n", (long long)math_peak);
}

static void math_tell_clones() {
    fprintf(stderr, "clones: %lld\n", (long long)math_clones);
}

__attribute__((constructor)) static void math_watch() {
    if (getenv("MATH_LISTS") != nullptr) {
        atexit(math_tell_live);
    }
    if (getenv("MATH_BYTES") != nullptr) {
        atexit(math_tell_bytes);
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

void *math_alloc(size_t bytes) {
    void *memory = malloc(bytes > 0 ? bytes : 1);
    if (memory == nullptr) {
        math_stop("out of memory");
    }
    return memory;
}

static void math_count_bytes(int64_t change) {
    math_held += change;
    if (math_held > math_peak) {
        math_peak = math_held;
    }
}

/* A block of a value: a text, a list, a function value or a heap. The
   standard library counts the bytes of each. */
void *math_take(size_t bytes) {
    void *memory = math_alloc(bytes);
    math_count_bytes((int64_t)bytes);
    return memory;
}

void *math_retake(void *memory, size_t old, size_t bytes) {
    void *grown = realloc(memory, bytes > 0 ? bytes : 1);
    if (grown == nullptr) {
        math_stop("out of memory");
    }
    math_count_bytes((int64_t)bytes - (int64_t)old);
    return grown;
}

void math_give(void *memory, size_t bytes) {
    free(memory);
    math_count_bytes(-(int64_t)bytes);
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

