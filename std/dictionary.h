#ifndef MATH_DICTIONARY_H
#define MATH_DICTIONARY_H

#include <stdint.h>

#include "array.h"

typedef struct Dictionary {
    unsigned char *data;
    int64_t count;
    int64_t capacity;
} Dictionary;

Dictionary Dictionary_new(int64_t count, const math_type *type);
Dictionary Dictionary_clone(const Dictionary *list, const math_type *type);
void Dictionary_drop(Dictionary list, const math_type *type);
void Dictionary_write(Dictionary list, const math_type *type);
void Dictionary_write_at(void *ptr, const math_type *inner);
int64_t Dictionary_count(const Dictionary *list);
bool Dictionary_is_empty(const Dictionary *list);
void *Dictionary_index(const Dictionary *list, const void *key, const math_type *type);
void *Dictionary_index_mut(Dictionary *list, void *key, const math_type *type);
void Dictionary_put(Dictionary *list, void *key, const void *value, const math_type *type);
Option Dictionary_get(const Dictionary *list, const void *key, const math_type *type);
bool Dictionary_contains(const Dictionary *list, const void *key, const math_type *type);
void Dictionary_remove(Dictionary *list, const void *key, const math_type *type);
Array Dictionary_keys(const Dictionary *list, const math_type *type);

uint64_t math_hash_double(uint64_t hash, double real);
uint64_t math_hash_bits(uint64_t hash, uint64_t bits);
bool math_eq_double(double first, double second);
bool math_eq_bits(uint64_t first, uint64_t second);

#endif
