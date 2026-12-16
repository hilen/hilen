#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "dictionary.h"
#include "memory.h"
#include "print.h"

enum { SLOT_EMPTY = 0, SLOT_FULL = 1, SLOT_GONE = 2 };

static unsigned char math_empty_dictionary[1] = {};

static int64_t math_states(int64_t capacity) {
    return (capacity + 7) / 8 * 8;
}

static size_t math_dictionary_bytes(int64_t capacity, const math_type *type) {
    return (size_t)(math_states(capacity) + capacity * type->slot);
}

static unsigned char *math_slot(const Dictionary *list, const math_type *type, int64_t at) {
    return list->data + math_states(list->capacity) + at * type->slot;
}

static unsigned char *math_value_at(const Dictionary *list, const math_type *type, int64_t at) {
    return math_slot(list, type, at) + type->value_at;
}

static Dictionary math_make(int64_t capacity, const math_type *type) {
    if (capacity == 0) {
        return (Dictionary){math_empty_dictionary, 0, 0};
    }
    size_t bytes = math_dictionary_bytes(capacity, type);
    unsigned char *data = malloc(bytes);
    memset(data, 0, bytes);
    math_live++;
    return (Dictionary){data, 0, capacity};
}

static void math_free(Dictionary *list, const math_type *type) {
    if (list->capacity > 0) {
        free(list->data);
        math_live--;
    }
}

static void math_each_entry(const Dictionary *list, const math_type *type, int up) {
    math_on_element value = up ? type->clone : type->release;
    math_on_element key = up ? type->key_clone : type->key_release;
    if (value == nullptr && key == nullptr) {
        return;
    }
    for (int64_t at = 0; at < list->capacity; at++) {
        if (list->data[at] != SLOT_FULL) {
            continue;
        }
        if (value != nullptr) {
            value(math_value_at(list, type, at), type->inner);
        }
        if (key != nullptr) {
            key(math_slot(list, type, at), type->key_inner);
        }
    }
}

void Dictionary_drop(Dictionary list, const math_type *type) {
    math_each_entry(&list, type, 0);
    math_free(&list, type);
}

void Dictionary_write(Dictionary list, const math_type *type) {
    math_print_hold();
    math_print_c(list.count == 0 ? "[:" : "[");
    bool first = true;
    for (int64_t at = 0; at < list.capacity; at++) {
        if (list.data[at] != SLOT_FULL) {
            continue;
        }
        if (!first) {
            math_print_c(" ");
        }
        first = false;
        type->key_write(math_slot(&list, type, at), type->key_inner);
        math_print_c(": ");
        type->write(math_value_at(&list, type, at), type->inner);
    }
    math_print_c("]");
    math_print_release();
}

void Dictionary_write_at(void *ptr, const math_type *inner) {
    Dictionary_write(*(Dictionary *)ptr, inner);
}

Dictionary Dictionary_clone(const Dictionary *list, const math_type *type) {
    if (list->data == nullptr) {
        return *list;
    }
    math_clones++;
    Dictionary copy = math_make(list->capacity, type);
    copy.count = list->count;
    if (list->capacity > 0) {
        memcpy(copy.data, list->data, math_dictionary_bytes(list->capacity, type));
    }
    math_each_entry(&copy, type, 1);
    return copy;
}

bool Dictionary_is_empty(const Dictionary *list) {
    return list->count == 0;
}

int64_t Dictionary_count(const Dictionary *list) {
    return list->count;
}

static double math_plain(double real) {
    if (real == 0) {
        return 0.0;
    }
    if (isnan(real)) {
        return NAN;
    }
    return real;
}

static uint64_t math_mix(uint64_t hash, uint64_t bits) {
    hash ^= bits + 0x9e3779b97f4a7c15u + (hash << 6) + (hash >> 2);
    hash ^= hash >> 31;
    hash *= 0xbf58476d1ce4e5b9u;
    hash ^= hash >> 29;
    return hash;
}

uint64_t math_hash_double(uint64_t hash, double real) {
    real = math_plain(real);
    uint64_t bits = 0;
    memcpy(&bits, &real, sizeof bits);
    return math_mix(hash, bits);
}

bool math_eq_double(double first, double second) {
    first = math_plain(first);
    second = math_plain(second);
    return memcmp(&first, &second, sizeof first) == 0;
}

uint64_t math_hash_bits(uint64_t hash, uint64_t bits) {
    return math_mix(hash, bits);
}

bool math_eq_bits(uint64_t first, uint64_t second) {
    return first == second;
}

static int64_t math_find_slot(const Dictionary *list, const void *key,
                                 const math_type *type) {
    if (list->capacity == 0) {
        return -1;
    }
    int64_t at = (int64_t)(type->key_hash(key) % (uint64_t)list->capacity);
    for (int64_t step = 0; step < list->capacity; step++) {
        if (list->data[at] == SLOT_EMPTY) {
            return -1;
        }
        if (list->data[at] == SLOT_FULL && type->key_same(math_slot(list, type, at), key)) {
            return at;
        }
        at = (at + 1) % list->capacity;
    }
    return -1;
}

Dictionary Dictionary_new(int64_t count, const math_type *type) {
    if (count == 0) {
        return math_make(0, type);
    }
    int64_t capacity = 8;
    while (capacity < count * 2) {
        capacity *= 2;
    }
    return math_make(capacity, type);
}

static void math_grow(Dictionary *list, const math_type *type) {
    Dictionary grown = math_make(list->capacity == 0 ? 8 : list->capacity * 2, type);
    grown.count = list->count;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        if (list->data[slot] != SLOT_FULL) {
            continue;
        }
        const unsigned char *from = math_slot(list, type, slot);
        int64_t at = (int64_t)(type->key_hash(from) % (uint64_t)grown.capacity);
        while (grown.data[at] == SLOT_FULL) {
            at = (at + 1) % grown.capacity;
        }
        grown.data[at] = SLOT_FULL;
        memcpy(math_slot(&grown, type, at), from, (size_t)type->slot);
    }
    math_free(list, type);
    *list = grown;
}

void *Dictionary_index_mut(Dictionary *list, void *key, const math_type *type) {
    int64_t found = math_find_slot(list, key, type);
    if (found >= 0) {
        if (type->key_release != nullptr) {
            type->key_release(key, type->key_inner);
        }
        return math_value_at(list, type, found);
    }
    int64_t taken = 0;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        taken += list->data[slot] != SLOT_EMPTY;
    }
    if ((taken + 1) * 2 > list->capacity) {
        math_grow(list, type);
    }
    int64_t at = (int64_t)(type->key_hash(key) % (uint64_t)list->capacity);
    while (list->data[at] == SLOT_FULL) {
        at = (at + 1) % list->capacity;
    }
    list->data[at] = SLOT_FULL;
    unsigned char *slot = math_slot(list, type, at);
    memset(slot, 0, (size_t)type->slot);
    memcpy(slot, key, (size_t)type->key_size);
    list->count++;
    return slot + type->value_at;
}

void Dictionary_put(Dictionary *list, void *key, const void *value, const math_type *type) {
    unsigned char *slot = Dictionary_index_mut(list, key, type);
    if (type->release != nullptr) {
        type->release(slot, type->inner);
    }
    memcpy(slot, value, (size_t)type->size);
}

Option Dictionary_get(const Dictionary *list, const void *key, const math_type *type) {
    int64_t at = math_find_slot(list, key, type);
    if (at < 0) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = math_value_at(list, type, at)};
}

bool Dictionary_contains(const Dictionary *list, const void *key, const math_type *type) {
    return math_find_slot(list, key, type) >= 0;
}

void *Dictionary_index(const Dictionary *list, const void *key, const math_type *type) {
    int64_t at = math_find_slot(list, key, type);
    if (at < 0) {
        math_stop("the dictionary has no such key");
    }
    return math_value_at(list, type, at);
}

void Dictionary_remove(Dictionary *list, const void *key, const math_type *type) {
    int64_t at = math_find_slot(list, key, type);
    if (at < 0) {
        return;
    }
    if (type->release != nullptr) {
        type->release(math_value_at(list, type, at), type->inner);
    }
    if (type->key_release != nullptr) {
        type->key_release(math_slot(list, type, at), type->key_inner);
    }
    list->data[at] = SLOT_GONE;
    list->count--;
}

Array Dictionary_keys(const Dictionary *list, const math_type *type) {
    math_type keys_type = {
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
        unsigned char *to = keys.data + next * keys_type.size;
        memcpy(to, math_slot(list, type, slot), (size_t)type->key_size);
        if (keys_type.clone != nullptr) {
            keys_type.clone(to, keys_type.inner);
        }
        next++;
    }
    return keys;
}
