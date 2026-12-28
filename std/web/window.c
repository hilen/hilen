#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>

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
WINDOW(text) uint32_t browser_text(HlWindow, char *, uint32_t);
WINDOW(text_input) bool browser_text_input(HlWindow, bool);
WINDOW(text_input_area) bool browser_text_input_area(HlWindow, int32_t, int32_t, int32_t, int32_t, int32_t);
WINDOW(edit_start) int32_t browser_edit_start(HlWindow);
WINDOW(edit_length) int32_t browser_edit_length(HlWindow);
WINDOW(scale) double browser_scale(HlWindow);
WINDOW(safe_inset) int32_t browser_safe_inset(HlWindow, int32_t);
WINDOW(suspended) bool browser_suspended(HlWindow);
WINDOW(touch_id) int32_t browser_touch_id(HlWindow);
WINDOW(touch) double browser_touch(HlWindow, int32_t);

static thread_local char *text = NULL;
static thread_local uint32_t capacity = 0;

HlWindow hl_window_open(const char *title, int32_t width, int32_t height, bool visible) {
    HlWindow handle = browser_open(title, width, height, visible);
    if (!handle) error = width <= 0 || height <= 0 ? "window dimensions must be positive" : "cannot open another browser window";
    return handle;
}

void hl_window_retain(HlWindow handle) {
    browser_retain(handle);
}

void hl_window_drop(HlWindow handle) {
    free(text);
    text = NULL;
    capacity = 0;
    browser_drop(handle);
}

int32_t hl_window_poll(HlWindow handle) {
    free(text);
    text = NULL;
    capacity = 0;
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

bool hl_window_text_input(HlWindow handle, bool enabled) {
    return browser_text_input(handle, enabled);
}

bool hl_window_text_input_area(HlWindow handle, int32_t x, int32_t y, int32_t width, int32_t height, int32_t cursor) {
    return browser_text_input_area(handle, x, y, width, height, cursor);
}

const char *hl_window_text(HlWindow handle) {
    uint32_t size = browser_text(handle, NULL, 0);
    if (size <= 1) return "";
    if (size > capacity) {
        char *next = realloc(text, size);
        if (!next) return "";
        text = next;
        capacity = size;
    }
    return browser_text(handle, text, capacity) <= capacity ? text : "";
}

int32_t hl_window_edit_start(HlWindow handle) {
    return browser_edit_start(handle);
}

int32_t hl_window_edit_length(HlWindow handle) {
    return browser_edit_length(handle);
}

double hl_window_scale(HlWindow handle) {
    return browser_scale(handle);
}

int32_t hl_window_safe_inset(HlWindow handle, int32_t edge) {
    return browser_safe_inset(handle, edge);
}

bool hl_window_suspended(HlWindow handle) {
    return browser_suspended(handle);
}

int64_t hl_window_touch_id(HlWindow handle) {
    return browser_touch_id(handle);
}

double hl_window_touch(HlWindow handle, int32_t axis) {
    return browser_touch(handle, axis);
}

bool hl_window_resize(HlWindow handle, int32_t width, int32_t height) {
    error = "the browser controls the window size";
    return false;
}
