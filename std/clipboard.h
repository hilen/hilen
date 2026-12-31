#ifndef HILEN_RUNTIME_CLIPBOARD_H
#define HILEN_RUNTIME_CLIPBOARD_H
#include "abi.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum ClipboardKind { CLIP_TEXT, CLIP_PNG, CLIP_FILES } ClipboardKind;
typedef struct ClipboardData {
    uint8_t *bytes;
    size_t size, capacity;
} ClipboardData;

HILEN_CALL ClipboardData* hl_clip_read(int32_t kind);
HILEN_CALL bool hl_clip_write(int32_t kind, const uint8_t *bytes, size_t size);
HILEN_CALL void hl_clip_free(ClipboardData *data);
#ifdef __ANDROID__
#include <jni.h>
void hl_clip_init(JNIEnv *env, jclass type);
#endif
#endif
