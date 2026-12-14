#ifndef MATH_DICTIONARY_H
#define MATH_DICTIONARY_H

#include <stdint.h>

#include "array.h"

/* A dictionary owns its keys and values, each key and its value in a slot of
   its own. */
typedef struct Dictionary {
    /* A byte of state for each slot, as many bytes more as fill 8, then the
       slots, each a key and its value. A dictionary with no capacity holds no
       block, its data is the empty dictionary of `dictionary.c`. Never null
       in a dictionary, null is the `None` of an optional one. */
    unsigned char *data;
    /* The keys. */
    int64_t count;
    /* The slots. */
    int64_t capacity;
} Dictionary;

Dictionary Dictionary_new(int64_t count, const math_type *type);
Dictionary Dictionary_clone(const Dictionary *list, const math_type *type);
void Dictionary_drop(Dictionary list, const math_type *type);
int64_t Dictionary_count(const Dictionary *list);
bool Dictionary_is_empty(const Dictionary *list);
void *Dictionary_index(const Dictionary *list, const void *key, const math_type *type);
void *Dictionary_index_mut(Dictionary *list, void *key, const math_type *type);
void Dictionary_put(Dictionary *list, void *key, const void *value, const math_type *type);
Option Dictionary_get(const Dictionary *list, const void *key, const math_type *type);
bool Dictionary_contains(const Dictionary *list, const void *key, const math_type *type);
void Dictionary_remove(Dictionary *list, const void *key, const math_type *type);
Array Dictionary_keys(const Dictionary *list, const math_type *type);

uint64_t math_hash_real(uint64_t hash, double real);
uint64_t math_hash_bits(uint64_t hash, uint64_t bits);
bool math_eq_real(double first, double second);
bool math_eq_bits(uint64_t first, uint64_t second);

#endif
