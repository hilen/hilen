#include "core.h"
#include "dictionary.h"
#include "memory.h"
#include "print.h"

enum { SLOT_EMPTY = 0, SLOT_FULL = 1, SLOT_GONE = 2 };

static unsigned char hilen_empty_dictionary[1] = {};

static int64_t hilen_states(int64_t capacity) {
    return (capacity + 7) / 8 * 8;
}

static size_t hilen_dictionary_bytes(int64_t capacity, const hilen_type* type) {
    return (size_t)(hilen_states(capacity) + capacity * type->slot);
}

static unsigned char* hilen_slot(const Dictionary* list, const hilen_type* type, int64_t at) {
    return list->data + hilen_states(list->capacity) + at * type->slot;
}

static unsigned char* hilen_slot_value(const Dictionary* list, const hilen_type* type, int64_t at) {
    return hilen_slot(list, type, at) + type->value_offset;
}

static Dictionary hilen_make_dictionary(int64_t capacity, const hilen_type* type) {
    if (capacity == 0) {
        return (Dictionary){hilen_empty_dictionary, 0, 0};
    }
    size_t bytes = hilen_dictionary_bytes(capacity, type);
    unsigned char* data = hl_alloc_zero(1, bytes);
    if (!data) hilen_stop("out of memory");
    hilen_live++;
    return (Dictionary){data, 0, capacity};
}

static void hilen_free(Dictionary* list) {
    if (list->capacity > 0) {
        hl_free(list->data);
        hilen_live--;
    }
}

static void hilen_each_entry(const Dictionary* list, const hilen_type* type, int up) {
    hilen_on_element value = up ? type->clone : type->release;
    hilen_on_element key = up ? type->key_clone : type->key_release;
    if (value == nullptr && key == nullptr) {
        return;
    }
    for (int64_t at = 0; at < list->capacity; at++) {
        if (list->data[at] != SLOT_FULL) {
            continue;
        }
        if (value != nullptr) {
            value(hilen_slot_value(list, type, at), type->inner);
        }
        if (key != nullptr) {
            key(hilen_slot(list, type, at), type->key_inner);
        }
    }
}

HILEN_CALL void Dictionary_drop(Dictionary list, const hilen_type* type) {
    hilen_each_entry(&list, type, 0);
    hilen_free(&list);
}

HILEN_CALL void Dictionary_write(Dictionary list, const hilen_type* type) {
    hilen_print_hold();
    hilen_print_c(list.count == 0 ? "[:" : "[");
    bool first = true;
    for (int64_t at = 0; at < list.capacity; at++) {
        if (list.data[at] != SLOT_FULL) {
            continue;
        }
        if (!first) {
            hilen_print_c(" ");
        }
        first = false;
        type->key_write(hilen_slot(&list, type, at), type->key_inner);
        hilen_print_c(": ");
        type->write(hilen_slot_value(&list, type, at), type->inner);
    }
    hilen_print_c("]");
    hilen_print_release();
}

HILEN_CALL Dictionary Dictionary_clone(const Dictionary* list, const hilen_type* type) {
    if (list->data == nullptr) {
        return *list;
    }
    hilen_clones++;
    Dictionary copy = hilen_make_dictionary(list->capacity, type);
    copy.count = list->count;
    if (list->capacity > 0) {
        __builtin_memcpy(copy.data, list->data, hilen_dictionary_bytes(list->capacity, type));
    }
    hilen_each_entry(&copy, type, 1);
    return copy;
}

HILEN_CALL bool Dictionary_is_empty(const Dictionary* list) {
    return list->count == 0;
}

HILEN_CALL int64_t Dictionary_count(const Dictionary* list) {
    return list->count;
}

static double hilen_plain(double real) {
    if (real == 0) {
        return 0.0;
    }
    if (__builtin_isnan(real)) {
        return __builtin_nan("");
    }
    return real;
}

static uint64_t hilen_mix(uint64_t hash, uint64_t bits) {
    hash ^= bits + 0x9e3779b97f4a7c15u + (hash << 6) + (hash >> 2);
    hash ^= hash >> 31;
    hash *= 0xbf58476d1ce4e5b9u;
    hash ^= hash >> 29;
    return hash;
}

HILEN_CALL uint64_t hilen_hash_double(uint64_t hash, double real) {
    real = hilen_plain(real);
    uint64_t bits = 0;
    __builtin_memcpy(&bits, &real, sizeof bits);
    return hilen_mix(hash, bits);
}

HILEN_CALL bool hilen_eq_double(double first, double second) {
    first = hilen_plain(first);
    second = hilen_plain(second);
    return __builtin_memcmp(&first, &second, sizeof first) == 0;
}

HILEN_CALL uint64_t hilen_hash_bits(uint64_t hash, uint64_t bits) {
    return hilen_mix(hash, bits);
}

HILEN_CALL bool hilen_eq_bits(uint64_t first, uint64_t second) {
    return first == second;
}

static int64_t hilen_find_slot(const Dictionary* list, const void* key,
                                 const hilen_type* type) {
    if (list->capacity == 0) {
        return -1;
    }
    int64_t at = (int64_t)(type->key_hash(key) % (uint64_t)list->capacity);
    for (int64_t step = 0; step < list->capacity; step++) {
        if (list->data[at] == SLOT_EMPTY) {
            return -1;
        }
        if (list->data[at] == SLOT_FULL && type->key_same(hilen_slot(list, type, at), key)) {
            return at;
        }
        at = (at + 1) % list->capacity;
    }
    return -1;
}

HILEN_CALL Dictionary Dictionary_new(int64_t count, const hilen_type* type) {
    if (count == 0) {
        return hilen_make_dictionary(0, type);
    }
    int64_t capacity = 8;
    while (capacity < count * 2) {
        capacity *= 2;
    }
    return hilen_make_dictionary(capacity, type);
}

static void hilen_grow(Dictionary* list, const hilen_type* type) {
    Dictionary grown = hilen_make_dictionary(list->capacity == 0 ? 8 : list->capacity * 2, type);
    grown.count = list->count;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        if (list->data[slot] != SLOT_FULL) {
            continue;
        }
        const unsigned char* from = hilen_slot(list, type, slot);
        int64_t at = (int64_t)(type->key_hash(from) % (uint64_t)grown.capacity);
        while (grown.data[at] == SLOT_FULL) {
            at = (at + 1) % grown.capacity;
        }
        grown.data[at] = SLOT_FULL;
        __builtin_memcpy(hilen_slot(&grown, type, at), from, (size_t)type->slot);
    }
    hilen_free(list);
    *list = grown;
}

HILEN_CALL void* Dictionary_index_mut(Dictionary* list, void* key, const hilen_type* type) {
    int64_t found = hilen_find_slot(list, key, type);
    if (found >= 0) {
        if (type->key_release != nullptr) {
            type->key_release(key, type->key_inner);
        }
        return hilen_slot_value(list, type, found);
    }
    int64_t taken = 0;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        taken += list->data[slot] != SLOT_EMPTY;
    }
    if ((taken + 1) * 2 > list->capacity) {
        hilen_grow(list, type);
    }
    int64_t at = (int64_t)(type->key_hash(key) % (uint64_t)list->capacity);
    while (list->data[at] == SLOT_FULL) {
        at = (at + 1) % list->capacity;
    }
    list->data[at] = SLOT_FULL;
    unsigned char* slot = hilen_slot(list, type, at);
    __builtin_memset(slot, 0, (size_t)type->slot);
    __builtin_memcpy(slot, key, (size_t)type->key_size);
    list->count++;
    return slot + type->value_offset;
}

HILEN_CALL void Dictionary_put(Dictionary* list, void* key, const void* value, const hilen_type* type) {
    unsigned char* slot = Dictionary_index_mut(list, key, type);
    if (type->release != nullptr) {
        type->release(slot, type->inner);
    }
    __builtin_memcpy(slot, value, (size_t)type->size);
}

HILEN_CALL Option Dictionary_get(const Dictionary* list, const void* key, const hilen_type* type) {
    int64_t at = hilen_find_slot(list, key, type);
    if (at < 0) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = hilen_slot_value(list, type, at)};
}

HILEN_CALL bool Dictionary_contains(const Dictionary* list, const void* key, const hilen_type* type) {
    return hilen_find_slot(list, key, type) >= 0;
}

HILEN_CALL void* Dictionary_index(const Dictionary* list, const void* key, const hilen_type* type) {
    int64_t at = hilen_find_slot(list, key, type);
    if (at < 0) {
        hilen_stop("the dictionary has no such key");
    }
    return hilen_slot_value(list, type, at);
}

HILEN_CALL void Dictionary_remove(Dictionary* list, const void* key, const hilen_type* type) {
    int64_t at = hilen_find_slot(list, key, type);
    if (at < 0) {
        return;
    }
    if (type->release != nullptr) {
        type->release(hilen_slot_value(list, type, at), type->inner);
    }
    if (type->key_release != nullptr) {
        type->key_release(hilen_slot(list, type, at), type->key_inner);
    }
    list->data[at] = SLOT_GONE;
    list->count--;
}

HILEN_CALL Array Dictionary_keys(const Dictionary* list, const hilen_type* type) {
    hilen_type keys_type = {
        .size = type->key_size,
        .slot = type->key_size,
        .clone = type->key_clone,
        .release = type->key_release,
        .inner = type->key_inner,
    };
    Array keys = Array_new(list->count, &keys_type);
    int64_t next = 0;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        if (list->data[slot] != SLOT_FULL) {
            continue;
        }
        unsigned char* to = Array_slot(&keys, next, keys_type.size);
        __builtin_memcpy(to, hilen_slot(list, type, slot), (size_t)type->key_size);
        if (keys_type.clone != nullptr) {
            keys_type.clone(to, keys_type.inner);
        }
        next++;
    }
    return keys;
}
