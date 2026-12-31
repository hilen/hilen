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
typedef void* HlPaint;
typedef void* HlTexture;

typedef enum HlTextureFormat {
    HL_TEXTURE_RGBA,
    HL_TEXTURE_MASK,
} HlTextureFormat;

typedef struct HlPaintVertex {
    float x, y;
    float u, v;
    float r, g, b, a;
} HlPaintVertex;

typedef enum HlPaintMode {
    HL_PAINT_COLOR,
    HL_PAINT_CLIP_PUSH,
    HL_PAINT_CLIP_POP,
    HL_PAINT_GRADIENT,
    HL_PAINT_SHADOW,
    HL_PAINT_RGBA_CUT,
    HL_PAINT_MASK_CUT,
} HlPaintMode;

typedef struct HlPaintDraw {
    HlTexture texture;
    uint32_t first, count;
    uint32_t x, y, width, height;
    uint32_t stencil;
    HlPaintMode mode;
    float effect[8];
} HlPaintDraw;
HILEN_CALL HlPaint hl_gpu_paint_new_samples(HlDevice device, uint32_t samples);
HILEN_CALL void hl_gpu_paint_drop(HlPaint paint);
HILEN_CALL HlTexture hl_gpu_texture_new(HlPaint paint, HlTextureFormat format, uint32_t width, uint32_t height);
HILEN_CALL void hl_gpu_texture_drop(HlTexture texture);
HILEN_CALL bool hl_gpu_texture_write(HlTexture texture, uint32_t x, uint32_t y, uint32_t w, uint32_t h,
                          const uint8_t* bytes, size_t count);
HILEN_CALL int32_t hl_gpu_paint(HlPaint paint, HlSurface surface, uint32_t width, uint32_t height,
                     const HlPaintVertex* vertices, size_t vertex_count,
                     const HlPaintDraw* draws, size_t draw_count);
#endif
