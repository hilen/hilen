#include <stdint.h>
#include <stdbool.h>

typedef void *HlWindow;

static thread_local const char *error = "";

#define WINDOW(name) __attribute__((import_module("hilen_window"), import_name(#name)))
WINDOW(open) HlWindow browser_open(const char *, int32_t, int32_t, bool);
WINDOW(retain) void browser_retain(HlWindow);
WINDOW(drop) void browser_drop(HlWindow);
WINDOW(poll) int32_t browser_poll(HlWindow);
WINDOW(dimension) int32_t browser_dimension(HlWindow, int32_t);
WINDOW(pointer) double browser_pointer(HlWindow, int32_t);
WINDOW(control_released) bool browser_control_released(HlWindow);
WINDOW(key) void browser_key(HlWindow, char *, uint32_t);

HlWindow hl_window_open(const char *title, int32_t width, int32_t height, bool visible) {
    HlWindow handle = browser_open(title, width, height, visible);
    if (!handle) error = width <= 0 || height <= 0 ? "window dimensions must be positive" : "cannot open another browser window";
    return handle;
}

void hl_window_retain(HlWindow handle) {
    browser_retain(handle);
}

void hl_window_drop(HlWindow handle) {
    browser_drop(handle);
}

int32_t hl_window_poll(HlWindow handle) {
    return browser_poll(handle);
}

int32_t hl_window_dimension(HlWindow handle, int32_t axis) {
    return browser_dimension(handle, axis);
}

double hl_window_pointer(HlWindow handle, int32_t axis) {
    return browser_pointer(handle, axis);
}

bool hl_window_control_released(HlWindow handle) {
    return browser_control_released(handle);
}

const char *hl_window_error(void) {
    return error;
}

const char *hl_window_key(HlWindow handle) {
    static thread_local char key[128] = {0};
    browser_key(handle, key, sizeof key);
    return key;
}

bool hl_window_resize(HlWindow handle, int32_t width, int32_t height) {
    error = "the browser controls the window size";
    return false;
}
