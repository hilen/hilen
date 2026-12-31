#ifndef HILEN_CORE_H
#define HILEN_CORE_H

#include "abi.h"
#include <stddef.h>
#include <stdint.h>

typedef enum HilenStream {
    HILEN_STREAM_TEXT,
    HILEN_STREAM_OUTPUT,
    HILEN_STREAM_ERRORS
} HilenStream;

HILEN_CALL void hl_write(int32_t stream, const char* bytes, size_t count);
HILEN_CALL void hl_flush(int32_t stream);
[[noreturn]] HILEN_CALL void hl_exit(int32_t code);
typedef void (HILEN_CALL* HilenExitHandler)(void);
HILEN_CALL void hl_at_exit(HilenExitHandler run);
HILEN_CALL const char* hl_variable(const char* name);
HILEN_CALL double hl_decimal64(const char* text);
HILEN_CALL float hl_decimal32(const char* text);
HILEN_CALL double hl_parse_real(const char* bytes, size_t size);
HILEN_CALL int64_t hl_parse_i64(const char* text);
HILEN_CALL void hl_wide_divide(const unsigned __int128* left, const unsigned __int128* right,
                    unsigned __int128* out, int32_t remainder);
HILEN_CALL void hl_wide_from_real(double magnitude, unsigned __int128* out);
HILEN_CALL size_t hl_wide_digits(char* end, const unsigned __int128* value);

HILEN_CALL __attribute__((malloc, alloc_size(1))) void* hl_alloc(size_t size);
HILEN_CALL __attribute__((malloc, alloc_size(1, 2))) void* hl_alloc_zero(size_t count, size_t size);
HILEN_CALL __attribute__((alloc_size(2))) void* hl_resize(void* data, size_t size);
HILEN_CALL void hl_free(void* data);

#endif
