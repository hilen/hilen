#ifndef MATH_MEMORY_H
#define MATH_MEMORY_H

#include <stddef.h>
#include <stdint.h>

/* The texts, lists, function values and heaps not freed yet, and the
   copies `clone()` made, for the counts the tests read. */
extern int64_t math_live;
extern int64_t math_clones;

[[noreturn]] void math_stop(const char *message);
void *math_alloc(size_t bytes);
/* A block of a value, whose bytes count for `MATH_BYTES`. */
void *math_take(size_t bytes);
void *math_retake(void *memory, size_t old, size_t bytes);
void math_give(void *memory, size_t bytes);

typedef struct math_bytes {
    char *bytes;
    size_t length;
    size_t capacity;
} math_bytes;

void math_add_bytes(math_bytes *to, const char *bytes, size_t length);

/* The hash every hash of 1 value starts from. */
#define MATH_HASH_START 0x9e3779b97f4a7c15u

#endif
