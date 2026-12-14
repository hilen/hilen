#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "array.h"
#include "memory.h"
#include "text.h"

/* Every empty array points here, so it takes no memory of its own. The code
   casts this address to a pointer of the element type, and C wants such a
   pointer aligned for its type, so it is aligned for every type. */
static alignas(max_align_t) unsigned char math_empty_array[1] = {};

static size_t math_array_bytes(int64_t capacity, const math_type *type) {
    return (size_t)(capacity * type->size);
}

static unsigned char *math_element(const Array *list, const math_type *type, int64_t at) {
    return list->data + at * type->size;
}

/* An array of no elements with a capacity of `capacity`. */
static Array math_make(int64_t capacity, const math_type *type) {
    if (capacity == 0) {
        return (Array){math_empty_array, 0, 0};
    }
    math_live++;
    return (Array){math_take(math_array_bytes(capacity, type)), 0, capacity};
}

/* Copies each element of an array where it stands, with `up`, or drops
   each one. */
static void math_each_element(const Array *list, const math_type *type, int up) {
    math_each value = up ? type->clone : type->release;
    if (value == nullptr) {
        return;
    }
    for (int64_t at = 0; at < list->count; at++) {
        value(math_element(list, type, at));
    }
}

void Array_drop(Array list, const math_type *type) {
    math_each_element(&list, type, 0);
    if (list.capacity > 0) {
        math_give(list.data, math_array_bytes(list.capacity, type));
        math_live--;
    }
}

/* A copy of an array, whose elements are copies too. */
Array Array_clone(const Array *list, const math_type *type) {
    if (list->data == nullptr) {
        return *list;
    }
    math_clones++;
    Array copy = math_make(list->capacity, type);
    copy.count = list->count;
    if (list->capacity > 0) {
        memcpy(copy.data, list->data, math_array_bytes(list->capacity, type));
    }
    math_each_element(&copy, type, 1);
    return copy;
}

int64_t Array_count(const Array *list) {
    return list->count;
}

bool Array_is_empty(const Array *list) {
    return list->count == 0;
}

/* A new array of `count` elements, which the caller fills. */
Array Array_new(int64_t count, const math_type *type) {
    Array list = math_make(count, type);
    list.count = count;
    return list;
}

static void math_out_of_range(const Array *list, int64_t index) {
    char message[128] = {};
    snprintf(message, sizeof message, "the index %lld is out of range of an array of %lld elements",
             (long long)index, (long long)list->count);
    math_stop(message);
}

/* The element at an index, which has to be in the array. */
void *Array_index(const Array *list, int64_t index, const math_type *type) {
    if (index < 0 || index >= list->count) {
        math_out_of_range(list, index);
    }
    return math_element(list, type, index);
}

/* The element at an index of an array, for a write. */
void *Array_index_mut(Array *list, int64_t index, const math_type *type) {
    return Array_index(list, index, type);
}

/* Gives an array a capacity of `capacity` elements. */
static void math_resize(Array *list, int64_t capacity, const math_type *type) {
    if (list->capacity == 0) {
        list->data = math_take(math_array_bytes(capacity, type));
        math_live++;
    } else if (capacity == 0) {
        math_give(list->data, math_array_bytes(list->capacity, type));
        math_live--;
        list->data = math_empty_array;
    } else {
        list->data = math_retake(list->data, math_array_bytes(list->capacity, type),
                                 math_array_bytes(capacity, type));
    }
    list->capacity = capacity;
}

/* Capacity for a new last element of an array. A full array grows its
   capacity by half. */
static unsigned char *math_new_last(Array *list, const math_type *type) {
    if (list->count == list->capacity) {
        int64_t capacity = list->capacity < 4 ? 4 : list->capacity + list->capacity / 2;
        math_resize(list, capacity, type);
    }
    list->count++;
    return math_element(list, type, list->count - 1);
}

/* The value moves in behind the last element. */
void Array_append(Array *list, const math_type *type, void *value) {
    memcpy(math_new_last(list, type), value, (size_t)type->size);
}

/* `reserve(n)`: capacity for exactly `more` elements behind the ones of an
   array. */
void Array_reserve(Array *list, int64_t more, const math_type *type) {
    if (more < 0) {
        char message[96] = {};
        snprintf(message, sizeof message, "`reserve` takes a count from 0 on, not %lld",
                 (long long)more);
        math_stop(message);
    }
    int64_t capacity = list->count + more;
    if (capacity > list->capacity) {
        math_resize(list, capacity, type);
    }
}

/* `shrink_to_fit()`: the capacity of an array becomes its count. */
void Array_shrink_to_fit(Array *list, const math_type *type) {
    if (list->capacity > list->count) {
        math_resize(list, list->count, type);
    }
}

/* A new array with the elements of `first`, then those of `second`. */
Array Array_add(const Array *first, const Array *second, const math_type *type) {
    Array list = Array_new(first->count + second->count, type);
    size_t left = (size_t)(first->count * type->size);
    if (left > 0) {
        memcpy(list.data, first->data, left);
    }
    if (second->count > 0) {
        memcpy(list.data + left, second->data, (size_t)(second->count * type->size));
    }
    math_each_element(&list, type, 1);
    return list;
}

/* The methods of an array. */

/* An index a method takes, which has to be from 0 to `most`. */
static int64_t math_place(const Array *list, int64_t index, int64_t most) {
    if (index < 0 || index > most) {
        math_out_of_range(list, index);
    }
    return index;
}

/* Takes the element at an index out of an array. */
void Array_remove(Array *list, int64_t index, const math_type *type) {
    int64_t at = math_place(list, index, list->count - 1);
    unsigned char *slot = math_element(list, type, at);
    if (type->release != nullptr) {
        type->release(slot);
    }
    size_t behind = (size_t)((list->count - at - 1) * type->size);
    memmove(slot, slot + type->size, behind);
    list->count--;
}

/* The value moves in at an index of an array. The elements from there on
   move up by 1. */
void Array_insert(Array *list, int64_t index, const math_type *type, void *value) {
    int64_t at = math_place(list, index, list->count);
    math_new_last(list, type);
    unsigned char *slot = math_element(list, type, at);
    size_t behind = (size_t)((list->count - at - 1) * type->size);
    memmove(slot + type->size, slot, behind);
    memcpy(slot, value, (size_t)type->size);
}

/* Takes the last element off an array. Gives its place, whose value the
   caller takes over. */
Option Array_pop(Array *list, const math_type *type) {
    if (list->count == 0) {
        return (Option){.tag = 1};
    }
    list->count--;
    return (Option){.tag = 0, .value = math_element(list, type, list->count)};
}

Option Array_first(const Array *list, const math_type *type) {
    if (list->count == 0) {
        return (Option){.tag = 1};
    }
    return (Option){.tag = 0, .value = math_element(list, type, 0)};
}

Option Array_last(const Array *list, const math_type *type) {
    if (list->count == 0) {
        return (Option){.tag = 1};
    }
    return (Option){.tag = 0, .value = math_element(list, type, list->count - 1)};
}

/* The index of the first element that `same` says is the same as the one
   at `value`, or -1. */
static int64_t math_find(const Array *list, const void *value, math_key_same same,
                         const math_type *type) {
    for (int64_t at = 0; at < list->count; at++) {
        if (same(math_element(list, type, at), value) != 0) {
            return at;
        }
    }
    return -1;
}

bool Array_contains(const Array *list, const void *value, math_key_same same,
                       const math_type *type) {
    return math_find(list, value, same, type) >= 0;
}

Option_Z Array_index_of(const Array *list, const void *value, math_key_same same,
                        const math_type *type) {
    int64_t at = math_find(list, value, same, type);
    if (at < 0) {
        return (Option_Z){.tag = 1};
    }
    return (Option_Z){.tag = 0, .as.Some._0 = at};
}

/* A new array with a copy of `count` elements of an array, from the
   element `from` on. */
static Array math_part(const Array *list, int64_t from, int64_t count,
                       const math_type *type) {
    Array part = Array_new(count, type);
    if (count > 0) {
        memcpy(part.data, math_element(list, type, from), (size_t)(count * type->size));
    }
    math_each_element(&part, type, 1);
    return part;
}

/* The elements from the index `from` to the index `to`, both in. With
   `to` below `from` there are none. */
Array Array_slice(const Array *list, int64_t from, int64_t to, const math_type *type) {
    if (to < from) {
        return math_part(list, 0, 0, type);
    }
    if (from < 0 || to >= list->count) {
        char message[128] = {};
        snprintf(message, sizeof message,
                 "the slice %lld to %lld is out of range of an array of %lld elements",
                 (long long)from, (long long)to, (long long)list->count);
        math_stop(message);
    }
    return math_part(list, from, to - from + 1, type);
}

Array Array_reversed(const Array *list, const math_type *type) {
    Array made = math_part(list, 0, list->count, type);
    for (int64_t at = 0; at < list->count; at++) {
        memcpy(math_element(&made, type, at),
               math_element(list, type, list->count - 1 - at), (size_t)type->size);
    }
    return made;
}

/* What a sort asks to put 2 elements in order: a function value of the
   program with its adapter, or with none the order of the element type. */
typedef struct math_order {
    int64_t size;
    math_key_less key_less;
    math_less less;
    const void *closure;
} math_order;

/* The element at `first` goes in front of the one at `second`. */
static int math_before(const math_order *order, const void *first, const void *second) {
    if (order->less != nullptr) {
        return order->less(order->closure, first, second) != 0;
    }
    return order->key_less(first, second) != 0;
}

/* Sorts `count` elements of `size` bytes at `data`, with `spare` as a
   block for half of them. 2 elements that neither goes in front of the other
   keep their order. */
static void math_merge_sort(unsigned char *data, unsigned char *spare, int64_t count,
                               const math_order *order) {
    if (count < 2) {
        return;
    }
    int64_t size = order->size;
    int64_t half = count / 2;
    math_merge_sort(data, spare, half, order);
    math_merge_sort(data + half * size, spare, count - half, order);
    size_t bytes = (size_t)size;
    memcpy(spare, data, (size_t)half * bytes);
    int64_t left = 0;
    int64_t right = half;
    int64_t to = 0;
    /* The left half waits in `spare`, so a write never reaches an
       element of the right half that is not read yet. */
    while (left < half && right < count) {
        if (math_before(order, data + right * size, spare + left * size)) {
            memmove(data + to * size, data + right * size, bytes);
            right++;
        } else {
            memcpy(data + to * size, spare + left * size, bytes);
            left++;
        }
        to++;
    }
    while (left < half) {
        memcpy(data + to * size, spare + left * size, bytes);
        left++;
        to++;
    }
}

static Array math_sort(const Array *list, const math_order *order, const math_type *type) {
    Array sorted = math_part(list, 0, list->count, type);
    unsigned char *spare = math_alloc((size_t)(list->count * type->size));
    math_merge_sort(sorted.data, spare, sorted.count, order);
    free(spare);
    return sorted;
}

/* A new array with the elements in the order `less` says. */
Array Array_sorted(const Array *list, math_key_less less, const math_type *type) {
    math_order order = {type->size, less, nullptr, nullptr};
    return math_sort(list, &order, type);
}

/* A new array with the elements in the order of a function value. */
Array Array_sorted_by(const Array *list, math_less less, const void *closure,
                      const math_type *type) {
    math_order order = {type->size, nullptr, less, closure};
    return math_sort(list, &order, type);
}

/* 1 text of the texts of an array, with `separator` between each 2. */
Text Array_join(const Array *list, TextView separator) {
    const Text *pieces = (const Text *)list->data;
    int64_t length = 0;
    for (int64_t at = 0; at < list->count; at++) {
        length += pieces[at].view.length;
    }
    if (list->count > 1) {
        length += (list->count - 1) * separator.length;
    }
    Text joined = Text_with_length(length);
    char *to = (char *)joined.view.bytes;
    for (int64_t at = 0; at < list->count; at++) {
        if (at > 0 && separator.length > 0) {
            memcpy(to, separator.bytes, (size_t)separator.length);
            to += separator.length;
        }
        if (pieces[at].view.length > 0) {
            memcpy(to, pieces[at].view.bytes, (size_t)pieces[at].view.length);
            to += pieces[at].view.length;
        }
    }
    return joined;
}
