#ifndef MATH_ARRAY_H
#define MATH_ARRAY_H

#include <stdint.h>

#include "option.h"

typedef struct Text Text;
typedef struct Array Array;

typedef void (*math_each)(void *);
typedef uint64_t (*math_key_hash)(const void *);
typedef int64_t (*math_key_same)(const void *, const void *);
typedef int64_t (*math_key_less)(const void *, const void *);

/* The table of an array or a dictionary type, which the code of a program
   gives each call. */
typedef struct {
    /* The bytes of an element, or of a value of a dictionary. */
    int64_t size;
    /* The bytes of a key. 0 for an array. */
    int64_t key_size;
    /* Where the value stands in the slot of its key, and the bytes of a
       slot. The bytes of an element for an array. */
    int64_t value_at;
    int64_t slot;
    /* Copy the lists and texts inside 1 element or value where it stands,
       and drop them. NULL when an element holds none. */
    math_each clone;
    math_each release;
    /* The same for a key, then the hash of a key and the compare of 2. */
    math_each key_clone;
    math_each key_release;
    math_key_hash key_hash;
    math_key_same key_same;
} math_type;

struct Array {
    int64_t count;
    int64_t room;
    unsigned char data[];
};

/* The function the compiler makes for `sorted_by`: it gives 2 elements to
   a function value of the program and says if the first goes in front. */
typedef int64_t (*math_less)(const void *, const void *, const void *);

Array *Array_new(int64_t count, const math_type *type);
Array *Array_clone(const Array *list, const math_type *type);
void Array_drop(Array *list, const math_type *type);
int64_t Array_count(const Array *list);
int64_t Array_is_empty(const Array *list);
void *Array_index(const Array *list, int64_t index, const math_type *type);
void *Array_index_mut(Array **place, int64_t index, const math_type *type);
void Array_append(Array **place, const math_type *type, void *value);
void Array_reserve(Array **place, int64_t more, const math_type *type);
void Array_shrink_to_fit(Array **place, const math_type *type);
Array *Array_add(const Array *first, const Array *second, const math_type *type);
void Array_remove(Array *list, int64_t index, const math_type *type);
void Array_insert(Array **place, int64_t index, const math_type *type, void *value);
Option Array_pop(Array *list, const math_type *type);
Option Array_first(const Array *list, const math_type *type);
Option Array_last(const Array *list, const math_type *type);
int64_t Array_contains(const Array *list, const void *value, math_key_same same,
                       const math_type *type);
Option_Z Array_index_of(const Array *list, const void *value, math_key_same same,
                        const math_type *type);
Array *Array_slice(const Array *list, int64_t from, int64_t to, const math_type *type);
Array *Array_reversed(const Array *list, const math_type *type);
Array *Array_sorted(const Array *list, math_key_less less, const math_type *type);
Array *Array_sorted_by(const Array *list, math_less less, const void *closure,
                       const math_type *type);
Text *Array_join(const Array *list, const Text *separator);

#endif
