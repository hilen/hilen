#ifndef MATH_MEMORY_H
#define MATH_MEMORY_H

#include <stddef.h>
#include <stdint.h>

extern _Atomic int64_t math_live;
extern _Atomic int64_t math_clones;

[[noreturn]] void math_stop(const char *message);

typedef struct math_bytes {
    char *bytes;
    size_t length;
    size_t capacity;
} math_bytes;

void math_add_bytes(math_bytes *to, const char *bytes, size_t length);

#define MATH_HASH_START 0x9e3779b97f4a7c15u

#endif
