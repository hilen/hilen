#include <math.h>
#include <string.h>

#include "abi.h"

HILEN_CALL void* bridge_memcpy(void* dst, const void* src, size_t size) {
    return memcpy(dst, src, size);
}

HILEN_CALL int bridge_memcmp(const void* a, const void* b, size_t size) {
    return memcmp(a, b, size);
}

HILEN_CALL char* bridge_strchr(const char* text, int c) {
    return strchr(text, c);
}

HILEN_CALL char* bridge_strrchr(const char* text, int c) {
    return strrchr(text, c);
}

HILEN_CALL size_t bridge_strlen(const char* text) {
    return strlen(text);
}

HILEN_CALL double bridge_floor(double value) {
    return floor(value);
}

HILEN_CALL double bridge_round(double value) {
    return round(value);
}

HILEN_CALL float bridge_truncf(float value) {
    return truncf(value);
}

HILEN_CALL void* bridge_memmove(void* dst, const void* src, size_t size) {
    return memmove(dst, src, size);
}

HILEN_CALL void* bridge_memset(void* dst, int byte, size_t size) {
    return memset(dst, byte, size);
}

HILEN_CALL float bridge_floorf(float value) {
    return floorf(value);
}

HILEN_CALL float bridge_ceilf(float value) {
    return ceilf(value);
}

HILEN_CALL float bridge_roundf(float value) {
    return roundf(value);
}
