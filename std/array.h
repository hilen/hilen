#ifndef MATH_ARRAY_H
#define MATH_ARRAY_H

#include <stdint.h>

#include "option.h"

typedef void (*math_each)(void *);
typedef uint64_t (*math_key_hash)(const void *);
typedef bool (*math_key_same)(const void *, const void *);
typedef bool (*math_key_less)(const void *, const void *);

/* The table of a list, a dictionary or a heap. `clone` and `release` copy
   or drop an element where it stands, `write` writes it the way `print`
   writes it inside a value, and each gets `inner`, the table of what an
   element holds when it is a list, a dictionary or a heap itself. The ones
   of a key get `key_inner`. A table has `write` only when the program
   writes the list. */
typedef struct math_type {
    int64_t size;
    int64_t key_size;
    int64_t value_at;
    int64_t slot;
    void (*clone)(void *ptr, const struct math_type *inner);
    void (*release)(void *ptr, const struct math_type *inner);
    void (*write)(void *ptr, const struct math_type *inner);
    void (*key_clone)(void *ptr, const struct math_type *inner);
    void (*key_release)(void *ptr, const struct math_type *inner);
    void (*key_write)(void *ptr, const struct math_type *inner);
    math_key_hash key_hash;
    math_key_same key_same;
    const struct math_type *inner;
    const struct math_type *key_inner;
} math_type;

typedef void (*math_on_element)(void *ptr, const math_type *inner);

typedef struct Array {
    unsigned char *data;
    int64_t count;
    int64_t capacity;
} Array;

typedef bool (*math_less)(const void *, const void *, const void *);

Array Array_new(int64_t count, const math_type *type);
Array Array_clone(const Array *list, const math_type *type);
void Array_clone_at(void *ptr, const math_type *inner);
void Array_drop_at(void *ptr, const math_type *inner);
void Array_drop(Array list, const math_type *type);
void Array_write(Array list, const math_type *type);
void Array_write_at(void *ptr, const math_type *inner);
int64_t Array_count(const Array *list);
bool Array_is_empty(const Array *list);
void *Array_index(const Array *list, int64_t index, const math_type *type);
void *Array_index_mut(Array *list, int64_t index, const math_type *type);
void Array_append(Array *list, const math_type *type, void *value);
void Array_reserve(Array *list, int64_t more, const math_type *type);
void Array_shrink_to_fit(Array *list, const math_type *type);
Array Array_add(const Array *first, const Array *second, const math_type *type);
void Array_remove(Array *list, int64_t index, const math_type *type);
void Array_insert(Array *list, int64_t index, const math_type *type, void *value);
Option Array_pop(Array *list, const math_type *type);
Option Array_first(const Array *list, const math_type *type);
Option Array_last(const Array *list, const math_type *type);
bool Array_contains(const Array *list, const void *value, math_key_same same,
                    const math_type *type);
Option_Z Array_index_of(const Array *list, const void *value, math_key_same same,
                        const math_type *type);
Array Array_slice(const Array *list, int64_t from, int64_t to, const math_type *type);
Array Array_reversed(const Array *list, const math_type *type);
Array Array_sorted(const Array *list, math_key_less less, const math_type *type);
Array Array_sorted_by(const Array *list, math_less less, const void *closure,
                      const math_type *type);

#endif
