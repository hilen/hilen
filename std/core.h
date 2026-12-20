#ifndef HILEN_CORE_H
#define HILEN_CORE_H

#include <stddef.h>
#include <stdint.h>

typedef enum HilenStream {
    HILEN_STREAM_TEXT,
    HILEN_STREAM_OUTPUT,
    HILEN_STREAM_ERRORS
} HilenStream;

void hl_write(int32_t stream, const char *bytes, size_t count);
void hl_flush(int32_t stream);
[[noreturn]] void hl_exit(int32_t code);
void hl_at_exit(void (*run)(void));
const char *hl_variable(const char *name);
double hl_parse_real(const char *bytes, size_t size);

__attribute__((malloc, alloc_size(1))) void *hl_alloc(size_t size);
__attribute__((malloc, alloc_size(1, 2))) void *hl_alloc_zero(size_t count, size_t size);
__attribute__((alloc_size(2))) void *hl_resize(void *data, size_t size);
void hl_free(void *data);

#endif
