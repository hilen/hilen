#ifndef MATH_DICTIONARY_H
#define MATH_DICTIONARY_H

#include <stdint.h>

#include "array.h"

typedef struct Dictionary Dictionary;

struct Dictionary {
    /* The keys. */
    int64_t count;
    /* The slots. */
    int64_t room;
    /* A byte of state for each slot, as many bytes more as fill 8, then the
       slots, each a key and its value. */
    unsigned char data[];
};

Dictionary *Dictionary_new(int64_t count, const math_type *type);
Dictionary *Dictionary_clone(const Dictionary *list, const math_type *type);
void Dictionary_drop(Dictionary *list, const math_type *type);
int64_t Dictionary_count(const Dictionary *list);
int64_t Dictionary_is_empty(const Dictionary *list);
void *Dictionary_index(const Dictionary *list, const void *key, const math_type *type);
void *Dictionary_index_mut(Dictionary **place, void *key, const math_type *type);
void Dictionary_put(Dictionary **place, void *key, const void *value, const math_type *type);
Option Dictionary_get(const Dictionary *list, const void *key, const math_type *type);
int64_t Dictionary_contains(const Dictionary *list, const void *key, const math_type *type);
void Dictionary_remove(Dictionary *list, const void *key, const math_type *type);
Array *Dictionary_keys(const Dictionary *list, const math_type *type);

uint64_t math_hash_real(uint64_t hash, double real);
uint64_t math_hash_bits(uint64_t hash, uint64_t bits);
int64_t math_eq_real(double first, double second);
int64_t math_eq_bits(uint64_t first, uint64_t second);

#endif
