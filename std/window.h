#ifndef HILEN_RUNTIME_WINDOW_H
#define HILEN_RUNTIME_WINDOW_H
#include "abi.h"
#include <stdint.h>
#include <stdbool.h>

typedef void *HlWindow;
HILEN_CALL HlWindow hl_window_open(const char* title, int32_t width, int32_t height, bool visible);
HILEN_CALL HlWindow hl_window_cover(const char* title, int32_t x, int32_t y, int32_t width, int32_t height);
HILEN_CALL const char* hl_window_error(void);
HILEN_CALL void hl_window_retain(HlWindow handle);
HILEN_CALL void hl_window_drop(HlWindow handle);
HILEN_CALL const char* hl_window_key(HlWindow handle);
HILEN_CALL bool hl_window_text_input(HlWindow handle, bool enabled);
HILEN_CALL bool hl_window_text_input_area(HlWindow handle, int32_t x, int32_t y, int32_t width, int32_t height, int32_t cursor);
HILEN_CALL const char* hl_window_text(HlWindow handle);
HILEN_CALL int32_t hl_window_edit_start(HlWindow handle);
HILEN_CALL int32_t hl_window_edit_length(HlWindow handle);
HILEN_CALL bool hl_window_control_released(HlWindow handle);
HILEN_CALL int32_t hl_window_poll(HlWindow handle);
HILEN_CALL bool hl_window_resize(HlWindow handle, int32_t width, int32_t height);
HILEN_CALL int32_t hl_window_dimension(HlWindow handle, int32_t axis);
HILEN_CALL double hl_window_pointer(HlWindow handle, int32_t axis);
HILEN_CALL bool hl_window_suspended(HlWindow handle);
HILEN_CALL double hl_window_scale(HlWindow handle);
HILEN_CALL int32_t hl_window_safe_inset(HlWindow handle, int32_t edge);
HILEN_CALL int64_t hl_window_touch_id(HlWindow handle);
HILEN_CALL double hl_window_touch(HlWindow handle, int32_t axis);
#endif
