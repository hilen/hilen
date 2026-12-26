#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "array.h"
#include "memory.h"
#include "print.h"
#include "text.h"

static size_t hilen_array_bytes(int64_t capacity, size_t width) {
    if (!width || (uint64_t)capacity > SIZE_MAX / width) hilen_stop("array too large");
    return (size_t)capacity * width;
}

HILEN_CALL void Array_free_storage(Array *list) {
    if (list->capacity) {
        free(list->data);
        hilen_live--;
    }
    list->data = nullptr;
    list->capacity = 0;
}

HILEN_CALL void Array_resize(Array *list, int64_t capacity, size_t width) {
    if (capacity < list->count || (list->count && !list->capacity)) hilen_stop("invalid array resize");
    if (!capacity) {
        Array_free_storage(list);
        return;
    }
    size_t bytes = hilen_array_bytes(capacity, width);
    void *data = realloc(list->data, bytes);
    if (!data) hilen_stop("out of memory");
    if (!list->capacity) hilen_live++;
    list->data = data;
    list->capacity = capacity;
}

static Array hilen_make(int64_t capacity, const hilen_type *type) {
    Array list = {};
    if (capacity) Array_resize(&list, capacity, type->size);
    return list;
}

static void hilen_each_element(const Array *list, const hilen_type *type, int up) {
    hilen_on_element value = up ? type->clone : type->release;
    if (value == nullptr) {
        return;
    }
    for (int64_t at = 0; at < list->count; at++) {
        value(Array_slot(list, at, type->size), type->inner);
    }
}

HILEN_CALL void Array_drop(Array list, const hilen_type *type) {
    if (list.capacity > 0) {
        hilen_each_element(&list, type, 0);
        Array_free_storage(&list);
    }
}

HILEN_CALL void Array_write(Array list, const hilen_type *type) {
    hilen_print_hold();
    hilen_print_c("[");
    for (int64_t at = 0; at < list.count; at++) {
        if (at > 0) {
            hilen_print_c(" ");
        }
        type->write(Array_slot(&list, at, type->size), type->inner);
    }
    hilen_print_c("]");
    hilen_print_release();
}

HILEN_CALL Array Array_clone(const Array *list, const hilen_type *type) {
    if (list->data == nullptr) {
        return *list;
    }
    hilen_clones++;
    int64_t capacity = list->capacity > 0 ? list->capacity : list->count;
    Array copy = hilen_make(capacity, type);
    copy.count = list->count;
    if (list->count > 0) {
        memcpy(copy.data, list->data, hilen_array_bytes(list->count, type->size));
    }
    hilen_each_element(&copy, type, 1);
    return copy;
}

HILEN_CALL int64_t Array_count(const Array *list) {
    return list->count;
}

HILEN_CALL bool Array_is_empty(const Array *list) {
    return list->count == 0;
}

HILEN_CALL Array Array_new(int64_t count, const hilen_type *type) {
    Array list = hilen_make(count, type);
    list.count = count;
    return list;
}

HILEN_CALL void *Array_index(const Array *list, int64_t index, const hilen_type *type) {
    return Array_slot(list, h_index(index, list->count, nullptr, 0), type->size);
}

HILEN_CALL void *Array_index_mut(Array *list, int64_t index, const hilen_type *type) {
    return Array_index(list, index, type);
}

HILEN_CALL void Array_append(Array *list, const hilen_type *type, void *value) {
    Array_push(list, value, type->size);
}

HILEN_CALL void Array_reserve(Array *list, int64_t more, const hilen_type *type) {
    if (more < 0) {
        char message[96] = {};
        snprintf(message, sizeof message, "`reserve` takes a count from 0 on, not %lld",
                 (long long)more);
        hilen_stop(message);
    }
    if (more > INT64_MAX - list->count) hilen_stop("array too large");
    int64_t capacity = list->count + more;
    if (capacity > list->capacity) {
        Array_resize(list, capacity, type->size);
    }
}

HILEN_CALL void Array_shrink_to_fit(Array *list, const hilen_type *type) {
    if (list->capacity > list->count) {
        Array_resize(list, list->count, type->size);
    }
}

HILEN_CALL Array Array_add(const Array *first, const Array *second, const hilen_type *type) {
    if (first->count > INT64_MAX - second->count) hilen_stop("array too large");
    Array list = Array_new(first->count + second->count, type);
    size_t left = hilen_array_bytes(first->count, type->size);
    if (left > 0) {
        memcpy(list.data, first->data, left);
    }
    if (second->count > 0) {
        memcpy((unsigned char *)list.data + left, second->data, hilen_array_bytes(second->count, type->size));
    }
    hilen_each_element(&list, type, 1);
    return list;
}

HILEN_CALL void Array_remove(Array *list, int64_t index, const hilen_type *type) {
    int64_t at = h_index(index, list->count, nullptr, 0);
    unsigned char *slot = Array_slot(list, at, type->size);
    if (type->release != nullptr) {
        type->release(slot, type->inner);
    }
    Array_remove_at(list, at, type->size);
}

HILEN_CALL void Array_remove_at(Array *list, int64_t index, size_t width) {
    unsigned char *slot = Array_slot(list, index, width);
    list->count--;
    memmove(slot, slot + width, (list->count - index) * width);
}

HILEN_CALL void Array_insert_at(Array *list, int64_t index, size_t width, const void *value) {
    Array_grow(list, width);
    unsigned char *slot = Array_slot(list, index, width);
    memmove(slot + width, slot, (list->count - index - 1) * width);
    memcpy(slot, value, width);
}

HILEN_CALL void Array_insert(Array *list, int64_t index, const hilen_type *type, void *value) {
    if (index != list->count) h_index(index, list->count, nullptr, 0);
    Array_insert_at(list, index, type->size, value);
}

HILEN_CALL Option Array_pop(Array *list, const hilen_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    list->count--;
    return (Option){.tag = OPTION_SOME, .value = Array_slot(list, list->count, type->size)};
}

HILEN_CALL Option Array_find(const Array *list, hilen_predicate wanted, const void *closure,
                  const hilen_type *type) {
    for (int64_t at = 0; at < list->count; at++) {
        void *item = Array_slot(list, at, type->size);
        if (wanted(closure, item)) {
            return (Option){.tag = OPTION_SOME, .value = item};
        }
    }
    return (Option){.tag = OPTION_NONE};
}

HILEN_CALL Option Array_first(const Array *list, const hilen_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = Array_slot(list, 0, type->size)};
}

HILEN_CALL Option Array_last(const Array *list, const hilen_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = Array_slot(list, list->count - 1, type->size)};
}

static int64_t hilen_find(const Array *list, const void *value, hilen_key_same same,
                         const hilen_type *type) {
    for (int64_t at = 0; at < list->count; at++) {
        if (same(Array_slot(list, at, type->size), value) != 0) {
            return at;
        }
    }
    return -1;
}

HILEN_CALL bool Array_contains(const Array *list, const void *value, hilen_key_same same,
                       const hilen_type *type) {
    return hilen_find(list, value, same, type) >= 0;
}

HILEN_CALL Option_I64 Array_index_of(const Array *list, const void *value, hilen_key_same same,
                        const hilen_type *type) {
    int64_t at = hilen_find(list, value, same, type);
    if (at < 0) {
        return (Option_I64){.tag = OPTION_NONE};
    }
    return (Option_I64){.tag = OPTION_SOME, .as.Some.value_0 = at};
}

static Array hilen_part(const Array *list, int64_t from, int64_t count,
                       const hilen_type *type) {
    Array part = Array_new(count, type);
    if (count > 0) {
        memcpy(part.data, Array_slot(list, from, type->size), hilen_array_bytes(count, type->size));
    }
    hilen_each_element(&part, type, 1);
    return part;
}

HILEN_CALL Array Array_slice_view(const Array *list, int64_t from, int64_t to, const hilen_type *type) {
    return Array_range(list, from, to, type->size, nullptr, 0);
}

HILEN_CALL Array Array_slice(const Array *list, int64_t from, int64_t to, const hilen_type *type) {
    Array view = Array_slice_view(list, from, to, type);
    return hilen_part(&view, 0, view.count, type);
}

HILEN_CALL Array Array_reversed(const Array *list, const hilen_type *type) {
    Array made = Array_new(list->count, type);
    for (int64_t at = 0; at < list->count; at++) {
        memcpy(Array_slot(&made, at, type->size),
               Array_slot(list, list->count - 1 - at, type->size), (size_t)type->size);
    }
    hilen_each_element(&made, type, 1);
    return made;
}

typedef struct hilen_order {
    int64_t size;
    hilen_key_less key_less;
    hilen_less less;
    const void *closure;
} hilen_order;

static int hilen_before(const hilen_order *order, const void *first, const void *second) {
    if (order->less != nullptr) {
        return order->less(order->closure, first, second) != 0;
    }
    return order->key_less(first, second) != 0;
}

static void hilen_merge_sort(unsigned char *data, unsigned char *spare, int64_t count,
                               const hilen_order *order) {
    if (count < 2) {
        return;
    }
    int64_t size = order->size;
    int64_t half = count / 2;
    hilen_merge_sort(data, spare, half, order);
    hilen_merge_sort(data + half * size, spare, count - half, order);
    size_t bytes = (size_t)size;
    memcpy(spare, data, (size_t)half * bytes);
    int64_t left = 0;
    int64_t right = half;
    int64_t to = 0;
    while (left < half && right < count) {
        if (hilen_before(order, data + right * size, spare + left * size)) {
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

static Array hilen_sort(const Array *list, const hilen_order *order, const hilen_type *type) {
    Array sorted = hilen_part(list, 0, list->count, type);
    if (list->count < 2) return sorted;
    unsigned char *spare = malloc(hilen_array_bytes(list->count, type->size));
    if (!spare) hilen_stop("out of memory");
    hilen_merge_sort(sorted.data, spare, sorted.count, order);
    free(spare);
    return sorted;
}

HILEN_CALL Array Array_sorted(const Array *list, hilen_key_less less, const hilen_type *type) {
    hilen_order order = {type->size, less, nullptr, nullptr};
    return hilen_sort(list, &order, type);
}

HILEN_CALL Array Array_sorted_by(const Array *list, hilen_less less, const void *closure,
                      const hilen_type *type) {
    hilen_order order = {type->size, nullptr, less, closure};
    return hilen_sort(list, &order, type);
}

HILEN_CALL Text Array_join(const Array *list, TextView separator) {
    const Text *pieces = (const Text *)list->data;
    int64_t length = 0;
    for (int64_t at = 0; at < list->count; at++) {
        if (pieces[at].size > INT64_MAX - length) hilen_stop("text too large");
        length += pieces[at].size;
    }
    if (list->count > 1) {
        if (separator.length > (INT64_MAX - length) / (list->count - 1)) hilen_stop("text too large");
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
