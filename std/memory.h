#ifndef HILEN_MEMORY_H
#define HILEN_MEMORY_H

#include "abi.h"
#include <stddef.h>
#include <stdint.h>

extern _Atomic int64_t hilen_live;
extern _Atomic int64_t hilen_clones;
extern bool hilen_count_heaps;

typedef struct HHeap {
    uint32_t strong;
    uint32_t weak;
    uint32_t readers;
    bool changing;
    bool alive;
    bool pooled;
    bool counted;
} HHeap;

static_assert(sizeof(HHeap) == 16);

HILEN_CALL HHeap* hilen_heap_alloc(size_t size);
HILEN_CALL void hilen_heap_free(HHeap* heap);

typedef struct HilenFailureHandler {
    void* context;
    void (HILEN_CALL* invoke)(void*, const char*, size_t);
    void (HILEN_CALL* release)(void*);
} HilenFailureHandler;

HILEN_CALL void hilen_set_failure_handler(HilenFailureHandler handler);
HILEN_CALL void hilen_report_failure(const char* message, size_t size);
[[noreturn]] HILEN_CALL void hilen_stop_number(const char* prefix, int64_t value, const char* suffix);
[[noreturn]] HILEN_CALL void hilen_stop(const char* message);

typedef struct hilen_bytes {
    char* bytes;
    size_t length;
    size_t capacity;
} hilen_bytes;

HILEN_CALL void hilen_add_bytes(hilen_bytes* to, const char* bytes, size_t length);
HILEN_CALL void* hilen_storage(size_t count, size_t size);
HILEN_CALL void* hilen_resize_storage(void* data, size_t size);
HILEN_CALL void hilen_drop_storage(void* data);

#define HILEN_HASH_START 0x9e3779b97f4a7c15u

#endif
