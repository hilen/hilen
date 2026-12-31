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
#include <stddef.h>
typedef struct HlFolderDialog HlFolderDialog;
typedef HlFolderDialog* HlFolderHandle;
HILEN_CALL HlFolderDialog* hl_window_folder_open(const char* title, const char* location);
HILEN_CALL bool hl_window_folder_ready(HlFolderDialog* dialog);
HILEN_CALL const char* hl_window_folder_path(HlFolderDialog* dialog);
HILEN_CALL void hl_window_folder_release(HlFolderDialog* dialog);
HILEN_CALL const char* hl_window_open_url(const char* url);
HILEN_CALL const char* hl_window_open_sign_in_page(const char* url);
HILEN_CALL bool hl_window_sign_in_page_dismissed(void);
HILEN_CALL void hl_window_close_sign_in_page(void);
HILEN_CALL bool hl_screen_acquire(void);
HILEN_CALL void hl_screen_release(void);
HILEN_CALL bool hl_screen_awake(void);
HILEN_CALL void hl_screen_active(bool active);
HILEN_CALL bool hl_window_wait_input(int32_t milliseconds);
HILEN_CALL bool hl_window_system_dark(void);
HILEN_CALL void hl_window_wake(void);
HILEN_CALL int64_t hl_window_thread(void);
typedef void* HlEvents;
HILEN_CALL HlEvents hl_events_new(HlWindow window);
HILEN_CALL bool hl_events_cover(HlEvents handle, int32_t x, int32_t y, int32_t width, int32_t height);
HILEN_CALL bool hl_events_icon(HlEvents handle, const uint8_t* png, size_t count);
HILEN_CALL bool hl_events_edit(HlEvents handle, bool enabled, int32_t x, int32_t y, int32_t height);
HILEN_CALL void hl_events_drop(HlEvents handle);
HILEN_CALL int32_t hl_events_next(HlEvents handle);
HILEN_CALL float hl_events_coord(HlEvents events, bool y);
HILEN_CALL double hl_events_scroll_time(HlEvents handle);
HILEN_CALL bool hl_events_modifier(HlEvents handle, int32_t key);
HILEN_CALL const char* hl_events_key(HlEvents handle, bool physical);
HILEN_CALL const char* hl_events_file(HlEvents handle);
HILEN_CALL const char* hl_events_pick(HlEvents handle);
HILEN_CALL const char* hl_events_problem(void);
HILEN_CALL bool hl_events_set_title(HlEvents handle, const char* title);
HILEN_CALL const char* hl_events_title(HlEvents handle);
HILEN_CALL bool hl_events_cursor(HlEvents handle, int32_t icon);
HILEN_CALL bool hl_events_mouse(HlEvents handle, bool captured, bool hidden);
HILEN_CALL float hl_events_motion(HlEvents events, bool y);
HILEN_CALL bool hl_window_resize_preview(HlWindow handle, bool enabled);
HILEN_CALL void hl_window_route_close_shortcut(void);
HILEN_CALL const char* hl_preview_error(void);
HILEN_CALL bool hl_preview_probe(int32_t x, int32_t y, int32_t color);
HILEN_CALL bool hl_preview(const uint8_t* pixels, size_t count_bytes, int32_t pw, int32_t ph, const char* test, int32_t w, int32_t h, float x, float y, bool pause);
HILEN_CALL bool hl_defer_failure(void);
#endif
