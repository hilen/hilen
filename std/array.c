#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "array.h"
#include "memory.h"
#include "print.h"
#include "text.h"

static alignas(max_align_t) unsigned char math_empty_array[1] = {};

static size_t math_array_bytes(int64_t capacity, const math_type *type) {
    size_t bytes = (size_t)(capacity * type->size);
    return bytes > 0 ? bytes : 1;
}

static unsigned char *math_element(const Array *list, const math_type *type, int64_t at) {
    return list->data + at * type->size;
}

static Array math_make(int64_t capacity, const math_type *type) {
    if (capacity == 0) {
        return (Array){math_empty_array, 0, 0};
    }
    math_live++;
    return (Array){malloc(math_array_bytes(capacity, type)), 0, capacity};
}

static void math_each_element(const Array *list, const math_type *type, int up) {
    math_on_element value = up ? type->clone : type->release;
    if (value == nullptr) {
        return;
    }
    for (int64_t at = 0; at < list->count; at++) {
        value(math_element(list, type, at), type->inner);
    }
}

void Array_drop(Array list, const math_type *type) {
    math_each_element(&list, type, 0);
    if (list.capacity > 0) {
        free(list.data);
        math_live--;
    }
}

void Array_write(Array list, const math_type *type) {
    math_print_hold();
    math_print_c("[");
    for (int64_t at = 0; at < list.count; at++) {
        if (at > 0) {
            math_print_c(" ");
        }
        type->write(math_element(&list, type, at), type->inner);
    }
    math_print_c("]");
    math_print_release();
}

void Array_write_at(void *ptr, const math_type *inner) {
    Array_write(*(Array *)ptr, inner);
}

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

void Array_clone_at(void *ptr, const math_type *inner) {
    Array *list = ptr;
    *list = Array_clone(list, inner);
}

void Array_drop_at(void *ptr, const math_type *inner) {
    Array_drop(*(Array *)ptr, inner);
}

int64_t Array_count(const Array *list) {
    return list->count;
}

bool Array_is_empty(const Array *list) {
    return list->count == 0;
}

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

void *Array_index(const Array *list, int64_t index, const math_type *type) {
    if (index < 0 || index >= list->count) {
        math_out_of_range(list, index);
    }
    return math_element(list, type, index);
}

void *Array_index_mut(Array *list, int64_t index, const math_type *type) {
    return Array_index(list, index, type);
}

static void math_resize(Array *list, int64_t capacity, const math_type *type) {
    if (list->capacity == 0) {
        list->data = malloc(math_array_bytes(capacity, type));
        math_live++;
    } else if (capacity == 0) {
        free(list->data);
        math_live--;
        list->data = math_empty_array;
    } else {
        list->data = realloc(list->data, math_array_bytes(capacity, type));
    }
    list->capacity = capacity;
}

static unsigned char *math_new_last(Array *list, const math_type *type) {
    if (list->count == list->capacity) {
        int64_t capacity = list->capacity < 4 ? 4 : list->capacity + list->capacity / 2;
        math_resize(list, capacity, type);
    }
    list->count++;
    return math_element(list, type, list->count - 1);
}

void Array_append(Array *list, const math_type *type, void *value) {
    memcpy(math_new_last(list, type), value, (size_t)type->size);
}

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

void Array_shrink_to_fit(Array *list, const math_type *type) {
    if (list->capacity > list->count) {
        math_resize(list, list->count, type);
    }
}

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

static int64_t math_place(const Array *list, int64_t index, int64_t most) {
    if (index < 0 || index > most) {
        math_out_of_range(list, index);
    }
    return index;
}

void Array_remove(Array *list, int64_t index, const math_type *type) {
    int64_t at = math_place(list, index, list->count - 1);
    unsigned char *slot = math_element(list, type, at);
    if (type->release != nullptr) {
        type->release(slot, type->inner);
    }
    size_t behind = (size_t)((list->count - at - 1) * type->size);
    memmove(slot, slot + type->size, behind);
    list->count--;
}

void Array_insert(Array *list, int64_t index, const math_type *type, void *value) {
    int64_t at = math_place(list, index, list->count);
    math_new_last(list, type);
    unsigned char *slot = math_element(list, type, at);
    size_t behind = (size_t)((list->count - at - 1) * type->size);
    memmove(slot + type->size, slot, behind);
    memcpy(slot, value, (size_t)type->size);
}

Option Array_pop(Array *list, const math_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    list->count--;
    return (Option){.tag = OPTION_SOME, .value = math_element(list, type, list->count)};
}

Option Array_first(const Array *list, const math_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = math_element(list, type, 0)};
}

Option Array_last(const Array *list, const math_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = math_element(list, type, list->count - 1)};
}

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
        return (Option_Z){.tag = OPTION_NONE};
    }
    return (Option_Z){.tag = OPTION_SOME, .as.Some.value_0 = at};
}

static Array math_part(const Array *list, int64_t from, int64_t count,
                       const math_type *type) {
    Array part = Array_new(count, type);
    if (count > 0) {
        memcpy(part.data, math_element(list, type, from), (size_t)(count * type->size));
    }
    math_each_element(&part, type, 1);
    return part;
}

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

typedef struct math_order {
    int64_t size;
    math_key_less key_less;
    math_less less;
    const void *closure;
} math_order;

static int math_before(const math_order *order, const void *first, const void *second) {
    if (order->less != nullptr) {
        return order->less(order->closure, first, second) != 0;
    }
    return order->key_less(first, second) != 0;
}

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
    unsigned char *spare = malloc((size_t)(list->count * type->size));
    math_merge_sort(sorted.data, spare, sorted.count, order);
    free(spare);
    return sorted;
}

Array Array_sorted(const Array *list, math_key_less less, const math_type *type) {
    math_order order = {type->size, less, nullptr, nullptr};
    return math_sort(list, &order, type);
}

Array Array_sorted_by(const Array *list, math_less less, const void *closure,
                      const math_type *type) {
    math_order order = {type->size, nullptr, less, closure};
    return math_sort(list, &order, type);
}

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
