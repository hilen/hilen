#ifndef HILEN_MEMORY_H
#define HILEN_MEMORY_H

#include <stddef.h>
#include <stdint.h>

extern _Atomic int64_t hilen_live;
extern _Atomic int64_t hilen_clones;

typedef struct HilenFailureHandler {
    void *context;
    void (*invoke)(void *, const char *, size_t);
    void (*release)(void *);
} HilenFailureHandler;

void hilen_set_failure_handler(HilenFailureHandler handler);
void hilen_report_failure(const char *message, size_t size);
[[noreturn]] void hilen_stop(const char *message);

typedef struct hilen_bytes {
    char *bytes;
    size_t length;
    size_t capacity;
} hilen_bytes;

void hilen_add_bytes(hilen_bytes *to, const char *bytes, size_t length);

#define HILEN_HASH_START 0x9e3779b97f4a7c15u

#endif
