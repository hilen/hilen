#ifndef HILEN_ARRAY_H
#define HILEN_ARRAY_H

#include "abi.h"
#include <stdint.h>

#include "option.h"

typedef void (HILEN_CALL *hilen_each)(void *);
typedef uint64_t (HILEN_CALL *hilen_key_hash)(const void *);
typedef int32_t (HILEN_CALL *hilen_key_same)(const void *, const void *);
typedef int32_t (HILEN_CALL *hilen_key_less)(const void *, const void *);

/* The table of a list, a dictionary or a heap. `clone` and `release` copy
   or drop an element where it stands, `write` writes it the way `print`
   writes it inside a value, and each gets `inner`, the table of what an
   element holds when it is a list, a dictionary or a heap itself. The ones
   of a key get `key_inner`. A table has `write` only when the program
   writes the list. */
typedef struct hilen_type {
    int64_t size;
    int64_t key_size;
    int64_t value_offset;
    int64_t slot;
    void (HILEN_CALL *clone)(void *ptr, const struct hilen_type *inner);
    void (HILEN_CALL *release)(void *ptr, const struct hilen_type *inner);
    void (HILEN_CALL *write)(void *ptr, const struct hilen_type *inner);
    void (HILEN_CALL *key_clone)(void *ptr, const struct hilen_type *inner);
    void (HILEN_CALL *key_release)(void *ptr, const struct hilen_type *inner);
    void (HILEN_CALL *key_write)(void *ptr, const struct hilen_type *inner);
    hilen_key_hash key_hash;
    hilen_key_same key_same;
    const struct hilen_type *inner;
    const struct hilen_type *key_inner;
} hilen_type;

typedef void (HILEN_CALL *hilen_on_element)(void *ptr, const hilen_type *inner);

typedef struct Array {
    unsigned char *data;
    int64_t count;
    /* A nonempty array with zero capacity borrows its elements. */
    int64_t capacity;
} Array;

typedef int32_t (HILEN_CALL *hilen_predicate)(const void *, const void *);
typedef int32_t (HILEN_CALL *hilen_less)(const void *, const void *, const void *);

HILEN_CALL Array Array_new(int64_t count, const hilen_type *type);
HILEN_CALL Array Array_clone(const Array *list, const hilen_type *type);
HILEN_CALL void Array_drop(Array list, const hilen_type *type);
HILEN_CALL void Array_write(Array list, const hilen_type *type);
HILEN_CALL int64_t Array_count(const Array *list);
HILEN_CALL bool Array_is_empty(const Array *list);
HILEN_CALL void *Array_index(const Array *list, int64_t index, const hilen_type *type);
HILEN_CALL void *Array_index_mut(Array *list, int64_t index, const hilen_type *type);
HILEN_CALL void Array_append(Array *list, const hilen_type *type, void *value);
HILEN_CALL void Array_reserve(Array *list, int64_t more, const hilen_type *type);
HILEN_CALL void Array_shrink_to_fit(Array *list, const hilen_type *type);
HILEN_CALL Array Array_add(const Array *first, const Array *second, const hilen_type *type);
HILEN_CALL void Array_remove(Array *list, int64_t index, const hilen_type *type);
HILEN_CALL void Array_insert(Array *list, int64_t index, const hilen_type *type, void *value);
HILEN_CALL Option Array_pop(Array *list, const hilen_type *type);
HILEN_CALL Option Array_find(const Array *list, hilen_predicate wanted, const void *closure,
                  const hilen_type *type);
HILEN_CALL Option Array_first(const Array *list, const hilen_type *type);
HILEN_CALL Option Array_last(const Array *list, const hilen_type *type);
HILEN_CALL bool Array_contains(const Array *list, const void *value, hilen_key_same same,
                    const hilen_type *type);
HILEN_CALL Option_I64 Array_index_of(const Array *list, const void *value, hilen_key_same same,
                        const hilen_type *type);
HILEN_CALL Array Array_slice_view(const Array *list, int64_t from, int64_t to, const hilen_type *type);
HILEN_CALL Array Array_slice(const Array *list, int64_t from, int64_t to, const hilen_type *type);
HILEN_CALL Array Array_reversed(const Array *list, const hilen_type *type);
HILEN_CALL Array Array_sorted(const Array *list, hilen_key_less less, const hilen_type *type);
HILEN_CALL Array Array_sorted_by(const Array *list, hilen_less less, const void *closure,
                      const hilen_type *type);

#endif
