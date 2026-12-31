#ifndef HILEN_DICTIONARY_H
#define HILEN_DICTIONARY_H

#include "abi.h"
#include <stdint.h>

#include "array.h"

typedef struct Dictionary {
    unsigned char* data;
    int64_t count;
    int64_t capacity;
} Dictionary;

#if UINTPTR_MAX == UINT64_MAX
static_assert(sizeof(Dictionary) == 24);
#endif

HILEN_CALL Dictionary Dictionary_new(int64_t count, const hilen_type* type);
HILEN_CALL Dictionary Dictionary_clone(const Dictionary* list, const hilen_type* type);
HILEN_CALL void Dictionary_drop(Dictionary list, const hilen_type* type);
HILEN_CALL void Dictionary_write(Dictionary list, const hilen_type* type);
HILEN_CALL int64_t Dictionary_count(const Dictionary* list);
HILEN_CALL bool Dictionary_is_empty(const Dictionary* list);
HILEN_CALL void* Dictionary_index(const Dictionary* list, const void* key, const hilen_type* type);
HILEN_CALL void* Dictionary_index_mut(Dictionary* list, void* key, const hilen_type* type);
HILEN_CALL void Dictionary_put(Dictionary* list, void* key, const void* value, const hilen_type* type);
HILEN_CALL Option Dictionary_get(const Dictionary* list, const void* key, const hilen_type* type);
HILEN_CALL bool Dictionary_contains(const Dictionary* list, const void* key, const hilen_type* type);
HILEN_CALL void Dictionary_remove(Dictionary* list, const void* key, const hilen_type* type);
HILEN_CALL Array Dictionary_keys(const Dictionary* list, const hilen_type* type);

HILEN_CALL uint64_t hilen_hash_double(uint64_t hash, double real);
HILEN_CALL uint64_t hilen_hash_bits(uint64_t hash, uint64_t bits);
HILEN_CALL bool hilen_eq_double(double first, double second);
HILEN_CALL bool hilen_eq_bits(uint64_t first, uint64_t second);

#endif
