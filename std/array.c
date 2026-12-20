#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "array.h"
#include "memory.h"
#include "print.h"
#include "text.h"

alignas(max_align_t) static unsigned char hilen_empty_array[1] = {};

static size_t hilen_array_bytes(int64_t capacity, const hilen_type *type) {
    size_t bytes = (size_t)(capacity * type->size);
    return bytes > 0 ? bytes : 1;
}

static unsigned char *hilen_element(const Array *list, const hilen_type *type, int64_t at) {
    return list->data + at * type->size;
}

static Array hilen_make(int64_t capacity, const hilen_type *type) {
    if (capacity == 0) {
        return (Array){hilen_empty_array, 0, 0};
    }
    hilen_live++;
    return (Array){malloc(hilen_array_bytes(capacity, type)), 0, capacity};
}

static void hilen_each_element(const Array *list, const hilen_type *type, int up) {
    hilen_on_element value = up ? type->clone : type->release;
    if (value == nullptr) {
        return;
    }
    for (int64_t at = 0; at < list->count; at++) {
        value(hilen_element(list, type, at), type->inner);
    }
}

HILEN_CALL void Array_drop(Array list, const hilen_type *type) {
    if (list.capacity > 0) {
        hilen_each_element(&list, type, 0);
        free(list.data);
        hilen_live--;
    }
}

HILEN_CALL void Array_write(Array list, const hilen_type *type) {
    hilen_print_hold();
    hilen_print_c("[");
    for (int64_t at = 0; at < list.count; at++) {
        if (at > 0) {
            hilen_print_c(" ");
        }
        type->write(hilen_element(&list, type, at), type->inner);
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
        memcpy(copy.data, list->data, hilen_array_bytes(list->count, type));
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

static void hilen_out_of_range(const Array *list, int64_t index) {
    char message[128] = {};
    snprintf(message, sizeof message, "the index %lld is out of range of an array of %lld elements",
             (long long)index, (long long)list->count);
    hilen_stop(message);
}

HILEN_CALL void *Array_index(const Array *list, int64_t index, const hilen_type *type) {
    if (index < 0 || index >= list->count) {
        hilen_out_of_range(list, index);
    }
    return hilen_element(list, type, index);
}

HILEN_CALL void *Array_index_mut(Array *list, int64_t index, const hilen_type *type) {
    return Array_index(list, index, type);
}

static void hilen_resize(Array *list, int64_t capacity, const hilen_type *type) {
    if (list->capacity == 0) {
        list->data = malloc(hilen_array_bytes(capacity, type));
        hilen_live++;
    } else if (capacity == 0) {
        free(list->data);
        hilen_live--;
        list->data = hilen_empty_array;
    } else {
        list->data = realloc(list->data, hilen_array_bytes(capacity, type));
    }
    list->capacity = capacity;
}

static unsigned char *hilen_new_last(Array *list, const hilen_type *type) {
    if (list->count == list->capacity) {
        int64_t capacity = list->capacity < 4 ? 4 : list->capacity + list->capacity / 2;
        hilen_resize(list, capacity, type);
    }
    list->count++;
    return hilen_element(list, type, list->count - 1);
}

HILEN_CALL void Array_append(Array *list, const hilen_type *type, void *value) {
    memcpy(hilen_new_last(list, type), value, (size_t)type->size);
}

HILEN_CALL void Array_reserve(Array *list, int64_t more, const hilen_type *type) {
    if (more < 0) {
        char message[96] = {};
        snprintf(message, sizeof message, "`reserve` takes a count from 0 on, not %lld",
                 (long long)more);
        hilen_stop(message);
    }
    int64_t capacity = list->count + more;
    if (capacity > list->capacity) {
        hilen_resize(list, capacity, type);
    }
}

HILEN_CALL void Array_shrink_to_fit(Array *list, const hilen_type *type) {
    if (list->capacity > list->count) {
        hilen_resize(list, list->count, type);
    }
}

HILEN_CALL Array Array_add(const Array *first, const Array *second, const hilen_type *type) {
    Array list = Array_new(first->count + second->count, type);
    size_t left = (size_t)(first->count * type->size);
    if (left > 0) {
        memcpy(list.data, first->data, left);
    }
    if (second->count > 0) {
        memcpy(list.data + left, second->data, (size_t)(second->count * type->size));
    }
    hilen_each_element(&list, type, 1);
    return list;
}

static int64_t hilen_place(const Array *list, int64_t index, int64_t most) {
    if (index < 0 || index > most) {
        hilen_out_of_range(list, index);
    }
    return index;
}

HILEN_CALL void Array_remove(Array *list, int64_t index, const hilen_type *type) {
    int64_t at = hilen_place(list, index, list->count - 1);
    unsigned char *slot = hilen_element(list, type, at);
    if (type->release != nullptr) {
        type->release(slot, type->inner);
    }
    size_t behind = (size_t)((list->count - at - 1) * type->size);
    memmove(slot, slot + type->size, behind);
    list->count--;
}

HILEN_CALL void Array_insert(Array *list, int64_t index, const hilen_type *type, void *value) {
    int64_t at = hilen_place(list, index, list->count);
    hilen_new_last(list, type);
    unsigned char *slot = hilen_element(list, type, at);
    size_t behind = (size_t)((list->count - at - 1) * type->size);
    memmove(slot + type->size, slot, behind);
    memcpy(slot, value, (size_t)type->size);
}

HILEN_CALL Option Array_pop(Array *list, const hilen_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    list->count--;
    return (Option){.tag = OPTION_SOME, .value = hilen_element(list, type, list->count)};
}

HILEN_CALL Option Array_find(const Array *list, hilen_predicate wanted, const void *closure,
                  const hilen_type *type) {
    for (int64_t at = 0; at < list->count; at++) {
        void *item = hilen_element(list, type, at);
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
    return (Option){.tag = OPTION_SOME, .value = hilen_element(list, type, 0)};
}

HILEN_CALL Option Array_last(const Array *list, const hilen_type *type) {
    if (list->count == 0) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = hilen_element(list, type, list->count - 1)};
}

static int64_t hilen_find(const Array *list, const void *value, hilen_key_same same,
                         const hilen_type *type) {
    for (int64_t at = 0; at < list->count; at++) {
        if (same(hilen_element(list, type, at), value) != 0) {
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
        memcpy(part.data, hilen_element(list, type, from), (size_t)(count * type->size));
    }
    hilen_each_element(&part, type, 1);
    return part;
}

HILEN_CALL Array Array_slice_view(const Array *list, int64_t from, int64_t to, const hilen_type *type) {
    if (to < from) {
        return (Array){hilen_empty_array, 0, 0};
    }
    if (from < 0 || to >= list->count) {
        char message[128] = {};
        snprintf(message, sizeof message,
                 "the slice %lld to %lld is out of range of an array of %lld elements",
                 (long long)from, (long long)to, (long long)list->count);
        hilen_stop(message);
    }
    return (Array){hilen_element(list, type, from), to - from + 1, 0};
}

HILEN_CALL Array Array_slice(const Array *list, int64_t from, int64_t to, const hilen_type *type) {
    Array view = Array_slice_view(list, from, to, type);
    return hilen_part(&view, 0, view.count, type);
}

HILEN_CALL Array Array_reversed(const Array *list, const hilen_type *type) {
    Array made = Array_new(list->count, type);
    for (int64_t at = 0; at < list->count; at++) {
        memcpy(hilen_element(&made, type, at),
               hilen_element(list, type, list->count - 1 - at), (size_t)type->size);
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
    unsigned char *spare = malloc((size_t)(list->count * type->size));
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
