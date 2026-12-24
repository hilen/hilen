#include "gpu.h"

typedef void *HlDevice;
typedef void *HlPipeline;

static thread_local char error[512] = {0};

#define GPU(name) __attribute__((import_module("hilen_gpu"), import_name(#name)))
GPU(request) HlDevice browser_request(char *);
GPU(ready) int32_t browser_ready(char *, HlDevice);
GPU(drop) void browser_device_drop(char *, HlDevice);
GPU(surface) HlSurface browser_surface(char *, HlDevice, void *);
GPU(offscreen) HlSurface browser_offscreen(char *, HlDevice, int32_t, int32_t);
GPU(surface_drop) void browser_surface_drop(char *, HlSurface);
GPU(pipeline) HlPipeline browser_pipeline(char *, HlDevice, const char *);
GPU(pipeline_drop) void browser_pipeline_drop(char *, HlPipeline);
GPU(draw) int32_t browser_draw(char *, HlSurface, HlPipeline, int32_t);
GPU(present_bgra) int32_t browser_present_bgra(char *, HlSurface, const uint8_t *, size_t, int32_t, int32_t);

const char *hl_gpu_error(void) {
    return error;
}

HlDevice hl_gpu_request(void) {
    return browser_request(error);
}

int32_t hl_gpu_ready(HlDevice device) {
    return browser_ready(error, device);
}

void hl_gpu_drop(HlDevice device) {
    browser_device_drop(error, device);
}

HlSurface hl_gpu_surface(HlDevice device, void *window) {
    return browser_surface(error, device, window);
}

HlSurface hl_gpu_offscreen(HlDevice device, int32_t width, int32_t height) {
    return browser_offscreen(error, device, width, height);
}

void hl_gpu_surface_drop(HlSurface surface) {
    browser_surface_drop(error, surface);
}

HlPipeline hl_gpu_pipeline(HlDevice device, const char *source) {
    return browser_pipeline(error, device, source);
}

void hl_gpu_pipeline_drop(HlPipeline pipeline) {
    browser_pipeline_drop(error, pipeline);
}

int32_t hl_gpu_draw(HlSurface surface, HlPipeline pipeline, int32_t vertices) {
    return browser_draw(error, surface, pipeline, vertices);
}

int32_t hl_gpu_present_bgra(HlSurface surface, const uint8_t *pixels, size_t count, int32_t width, int32_t height) {
    return browser_present_bgra(error, surface, pixels, count, width, height);
}
