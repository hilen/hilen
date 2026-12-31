#ifndef HILEN_RUNTIME_GRAPHICS_H
#define HILEN_RUNTIME_GRAPHICS_H
#include "window.h"
#include <stddef.h>

typedef void *HlDevice;
typedef void *HlSurface;
typedef void *HlPipeline;

HILEN_CALL const char* hl_gpu_error(void);
HILEN_CALL HlDevice hl_gpu_request(void);
HILEN_CALL int32_t hl_gpu_ready(HlDevice device);
HILEN_CALL void hl_gpu_drop(HlDevice device);
HILEN_CALL HlSurface hl_gpu_surface(HlDevice device, HlWindow window);
HILEN_CALL HlSurface hl_gpu_offscreen(HlDevice device, int32_t width, int32_t height);
HILEN_CALL void hl_gpu_surface_drop(HlSurface surface);
HILEN_CALL HlPipeline hl_gpu_pipeline(HlDevice device, const char *source);
HILEN_CALL void hl_gpu_pipeline_drop(HlPipeline pipeline);
HILEN_CALL int32_t hl_gpu_draw(HlSurface surface, HlPipeline pipeline, int32_t vertices);
HILEN_CALL int32_t hl_gpu_present_bgra(HlSurface surface, const uint8_t *pixels, size_t count, int32_t width, int32_t height);
HILEN_CALL bool hl_gpu_read_bgra(HlSurface surface, uint8_t *pixels, size_t count);
#endif
