#pragma once
#include <stdint.h>
#include <stddef.h>

typedef void *HlSurface;
int32_t hl_gpu_present_bgra(HlSurface surface, const uint8_t *pixels, size_t count, int32_t width, int32_t height);
