#if defined(__linux__) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif
#include "clipboard.h"
#include <stdlib.h>
#include <string.h>

HILEN_CALL void hl_clip_free(ClipboardData *data) {
    free(data->bytes);
    free(data);
}

static bool clip_append(ClipboardData *data, const void *bytes, size_t count) {
    if (!count) return true;
    if (count > SIZE_MAX / 2 - data->size) return false;
    size_t needed = data->size + count;
    if (needed > data->capacity) {
        uint8_t *next = realloc(data->bytes, needed * 2);
        if (!next) return false;
        data->bytes = next;
        data->capacity = needed * 2;
    }
    memcpy(data->bytes + data->size, bytes, count);
    data->size = needed;
    return true;
}

#if defined(__APPLE__)
#include "clip_apple.h"
#elif defined(_WIN32)
#include "clip_windows.h"
#elif defined(__ANDROID__)
#include "clip_android.h"
#elif defined(__linux__)
#include "clip_linux.h"
#else
static bool clip_load(int kind, ClipboardData *data) { return false; }
static bool clip_store(int kind, const uint8_t *bytes, size_t size) { return false; }
#endif

static bool clip_png(const uint8_t *bytes, size_t size) {
    return size >= 33 && !memcmp(bytes, "\x89PNG\r\n\x1a\n\0\0\0\rIHDR", 16);
}

HILEN_CALL ClipboardData* hl_clip_read(int32_t kind) {
    ClipboardData *data = calloc(1, sizeof(*data));
    if (!data) return NULL;
    if (!clip_load(kind, data) || (kind == CLIP_PNG && !clip_png(data->bytes, data->size)) ||
        (kind == CLIP_FILES && !data->size)) {
        hl_clip_free(data);
        return NULL;
    }
    return data;
}

HILEN_CALL bool hl_clip_write(int32_t kind, const uint8_t *bytes, size_t size) {
    if (kind == CLIP_PNG && !clip_png(bytes, size)) return false;
    if (kind == CLIP_FILES && (!size || bytes[size - 1])) return false;
    return clip_store(kind, size ? bytes : (const uint8_t *)"", size);
}
