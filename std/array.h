#ifndef HILEN_ARRAY_H
#define HILEN_ARRAY_H

#include "abi.h"
#include <stddef.h>
#include <stdint.h>

#include "failure.h"
#include "option.h"

typedef void (HILEN_CALL* hilen_each)(void*);
typedef uint64_t (HILEN_CALL* hilen_key_hash)(const void*);
typedef int32_t (HILEN_CALL* hilen_key_same)(const void*, const void*);
typedef int32_t (HILEN_CALL* hilen_key_less)(const void*, const void*);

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
    void (HILEN_CALL* clone)(void* ptr, const struct hilen_type* inner);
    void (HILEN_CALL* release)(void* ptr, const struct hilen_type* inner);
    void (HILEN_CALL* write)(void* ptr, const struct hilen_type* inner);
    void (HILEN_CALL* key_clone)(void* ptr, const struct hilen_type* inner);
    void (HILEN_CALL* key_release)(void* ptr, const struct hilen_type* inner);
    void (HILEN_CALL* key_write)(void* ptr, const struct hilen_type* inner);
    hilen_key_hash key_hash;
    hilen_key_same key_same;
    const struct hilen_type* inner;
    const struct hilen_type* key_inner;
} hilen_type;

typedef void (HILEN_CALL* hilen_on_element)(void* ptr, const hilen_type* inner);

typedef struct Array {
    struct Array* owner;
    void* data;
    int64_t count;
    /* A nonempty array with zero capacity borrows its elements. */
    int64_t capacity;
    _Atomic size_t refs;
} Array;

#if UINTPTR_MAX == UINT64_MAX
static_assert(sizeof(Array) == 40);
#endif

HILEN_CALL void Array_resize(Array* list, int64_t capacity, size_t width);
HILEN_CALL void Array_free_storage(Array* list);
HILEN_CALL void Array_insert_at(Array* list, int64_t index, size_t width, const void* value);
HILEN_CALL void Array_remove_at(Array* list, int64_t index, size_t width);

static inline int64_t h_index(int64_t index, int64_t count, const char* file, int line) {
    if ((uint64_t)index >= (uint64_t)count) {
        h_stop(file, line, "the index %d is out of range of an array of %d elements", "", index, count, 0);
    }
    return index;
}

static inline void* Array_slot(const Array* list, int64_t index, size_t width) {
    return (unsigned char*)list->data + (size_t)index * width;
}

static inline Array Array_range(const Array* base, int64_t first, int64_t last, size_t width, const char* file, int line) {
    if (first > last) return (Array){};
    if (first < 0 || last >= base->count) {
        h_stop(file, line, "the slice %d to %d is out of range of an array of %d elements", "", first, last, base->count);
    }
    return (Array){.data = Array_slot(base, first, width), .count = last - first + 1};
}

static inline void Array_grow(Array* list, size_t width) {
    if (list->count >= list->capacity) {
        if (list->count > list->capacity) hilen_stop("cannot append to a slice");
        if (list->capacity > INT64_MAX / 2) hilen_stop("array too large");
        Array_resize(list, list->capacity ? list->capacity * 2 : 4, width);
    }
    list->count++;
}

static inline void Array_push(Array* list, const void* value, size_t width) {
    Array_grow(list, width);
    __builtin_memcpy(Array_slot(list, list->count - 1, width), value, width);
}

typedef int32_t (HILEN_CALL* hilen_predicate)(const void*, const void*);
typedef int32_t (HILEN_CALL* hilen_less)(const void*, const void*, const void*);

HILEN_CALL Array Array_new(int64_t count, const hilen_type* type);
HILEN_CALL Array Array_clone(const Array* list, const hilen_type* type);
HILEN_CALL void Array_drop(Array list, const hilen_type* type);
HILEN_CALL void Array_write(Array list, const hilen_type* type);
HILEN_CALL int64_t Array_count(const Array* list);
HILEN_CALL bool Array_is_empty(const Array* list);
HILEN_CALL void* Array_index(const Array* list, int64_t index, const hilen_type* type);
HILEN_CALL void* Array_index_mut(Array* list, int64_t index, const hilen_type* type);
HILEN_CALL void Array_append(Array* list, const hilen_type* type, void* value);
HILEN_CALL void Array_reserve(Array* list, int64_t more, const hilen_type* type);
HILEN_CALL void Array_shrink_to_fit(Array* list, const hilen_type* type);
HILEN_CALL Array Array_add(const Array* first, const Array* second, const hilen_type* type);
HILEN_CALL void Array_remove(Array* list, int64_t index, const hilen_type* type);
HILEN_CALL void Array_insert(Array* list, int64_t index, const hilen_type* type, void* value);
HILEN_CALL Option Array_pop(Array* list, const hilen_type* type);
HILEN_CALL Option Array_find(const Array* list, hilen_predicate wanted, const void* closure,
                  const hilen_type* type);
HILEN_CALL Option Array_first(const Array* list, const hilen_type* type);
HILEN_CALL Option Array_last(const Array* list, const hilen_type* type);
HILEN_CALL bool Array_contains(const Array* list, const void* value, hilen_key_same same,
                    const hilen_type* type);
HILEN_CALL Option_I64 Array_index_of(const Array* list, const void* value, hilen_key_same same,
                        const hilen_type* type);
HILEN_CALL Array Array_slice_view(const Array* list, int64_t from, int64_t to, const hilen_type* type);
HILEN_CALL Array Array_slice(const Array* list, int64_t from, int64_t to, const hilen_type* type);
HILEN_CALL Array Array_reversed(const Array* list, const hilen_type* type);
HILEN_CALL Array Array_sorted(const Array* list, hilen_key_less less, const hilen_type* type);
HILEN_CALL Array Array_sorted_by(const Array* list, hilen_less less, const void* closure,
                      const hilen_type* type);

#endif
