#define _WIN32_WINNT 0x0A00
#define NTDDI_VERSION 0x0A000003
#include "window.h"
#include <windows.h>
#include <windowsx.h>
#include <imm.h>
#include <stdlib.h>
#include <stdio.h>

typedef struct WindowEvent {
    int kind;
    double x, y, pressure;
    int64_t finger;
    int edit_start, edit_length;
    bool released;
    char text[128];
    struct WindowEvent *next;
} WindowEvent;

typedef struct WindowState {
    HWND hwnd;
    LONG refs;
    bool typing, pressed, control;
    WCHAR high;
    WindowEvent current, *head, *tail;
} WindowState;

static thread_local char error[128];

static WindowEvent *enqueue(WindowState *state, int kind) {
    WindowEvent *event = calloc(1, sizeof(*event));
    if (!event) abort();
    event->kind = kind;
    event->edit_start = event->edit_length = -1;
    if (state->tail) state->tail->next = event;
    else state->head = event;
    state->tail = event;
    return event;
}

static double density(HWND window) {
    UINT dpi = GetDpiForWindow(window);
    return dpi ? dpi / 96.0 : 1;
}

static LRESULT CALLBACK receive(HWND hwnd, UINT message, WPARAM key, LPARAM data) {
    WindowState *state = (WindowState *)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if (!state) return DefWindowProcW(hwnd, message, key, data);
    switch (message) {
    case WM_CLOSE:
        enqueue(state, 3);
        return 0;
    case WM_PAINT:
        ValidateRect(hwnd, NULL);
        enqueue(state, 1);
        return 0;
    case WM_SIZE:
        enqueue(state, 2);
        return 0;
    case WM_DPICHANGED: {
        RECT *area = (RECT *)data;
        SetWindowPos(hwnd, NULL, area->left, area->top, area->right-area->left, area->bottom-area->top,
                     SWP_NOZORDER | SWP_NOACTIVATE);
        enqueue(state, 2);
        return 0;
    }
    case WM_KILLFOCUS:
        state->pressed = state->control = false;
        state->high = 0;
        break;
    case WM_POINTERDOWN:
    case WM_POINTERUPDATE:
    case WM_POINTERUP: {
        POINTER_TOUCH_INFO touch;
        if (!GetPointerTouchInfo(GET_POINTERID_WPARAM(key), &touch)) break;
        POINT point = touch.pointerInfo.ptPixelLocation;
        ScreenToClient(hwnd, &point);
        int kind = message == WM_POINTERDOWN ? 9 : message == WM_POINTERUP ? 11 : 10;
        if (touch.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED) kind = 12;
        WindowEvent *event = enqueue(state, kind);
        event->finger = touch.pointerInfo.pointerId;
        event->x = point.x / density(hwnd);
        event->y = point.y / density(hwnd);
        event->pressure = touch.pressure / 1024.0;
        if (kind == 11 && (touch.pointerInfo.pointerFlags & POINTER_FLAG_PRIMARY)) {
            WindowEvent *tap = enqueue(state, 4);
            tap->x = event->x;
            tap->y = event->y;
        }
        return 0;
    }
    case WM_IME_COMPOSITION:
        if (state->typing && (data & GCS_COMPSTR)) {
            HIMC context = ImmGetContext(hwnd);
            if (!context) break;
            WCHAR text[32] = {0};
            LONG bytes = ImmGetCompositionStringW(context, GCS_COMPSTR, text, sizeof(text));
            if (bytes >= 0 && bytes <= sizeof(text)) {
                WindowEvent *event = enqueue(state, 8);
                event->edit_start = ImmGetCompositionStringW(context, GCS_CURSORPOS, NULL, 0);
                event->edit_length = 0;
                WideCharToMultiByte(CP_UTF8, 0, text, bytes / sizeof(WCHAR), event->text, sizeof(event->text)-1, NULL, NULL);
            }
            ImmReleaseContext(hwnd, context);
        }
        break;
    case WM_LBUTTONDOWN:
        state->pressed = true;
        SetCapture(hwnd);
        return 0;
    case WM_LBUTTONUP:
        if (state->pressed) {
            state->pressed = false;
            ReleaseCapture();
            WindowEvent *event = enqueue(state, 4);
            event->x = GET_X_LPARAM(data) / density(hwnd);
            event->y = GET_Y_LPARAM(data) / density(hwnd);
        }
        return 0;
    case WM_KEYDOWN:
    case WM_KEYUP: {
        bool down = message == WM_KEYDOWN;
        WindowEvent *event = enqueue(state, down ? 5 : 6);
        WCHAR name[64] = {0};
        GetKeyNameTextW((LONG)data, name, 64);
        WideCharToMultiByte(CP_UTF8, 0, name, -1, event->text, sizeof(event->text), NULL, NULL);
        if (key == VK_CONTROL) {
            event->released = state->control && !down;
            state->control = down;
        }
        return 0;
    }
    case WM_CHAR:
        if (state->typing && key >= 32) {
            if (IS_HIGH_SURROGATE(key)) {
                state->high = (WCHAR)key;
                return 0;
            }
            WCHAR chars[] = {state->high, (WCHAR)key, 0};
            WindowEvent *event = enqueue(state, 7);
            WideCharToMultiByte(CP_UTF8, 0, chars + !state->high, -1, event->text, sizeof(event->text), NULL, NULL);
            state->high = 0;
        }
        return 0;
    }
    return DefWindowProcW(hwnd, message, key, data);
}

static HlWindow create(const char *title, int x, int y, int w, int h, bool visible, bool cover) {
    if (w <= 0 || h <= 0) {
        strcpy(error, "window dimensions must be positive");
        return NULL;
    }
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    HINSTANCE module = GetModuleHandleW(NULL);
    WNDCLASSW cls = {.lpfnWndProc = receive, .hInstance = module, .lpszClassName = L"HilenWindow",
                     .hCursor = LoadCursorW(NULL, MAKEINTRESOURCEW(32512))};
    if (!RegisterClassW(&cls) && GetLastError() != ERROR_CLASS_ALREADY_EXISTS) goto failed;
    int count = MultiByteToWideChar(CP_UTF8, 0, title, -1, NULL, 0);
    WCHAR *name = calloc(count, sizeof(WCHAR));
    if (!name || !count) { free(name); goto failed; }
    MultiByteToWideChar(CP_UTF8, 0, title, -1, name, count);
    DWORD style = cover ? WS_POPUP : WS_OVERLAPPEDWINDOW;
    UINT dpi = GetDpiForSystem();
    RECT r = {0, 0, MulDiv(w, dpi, 96), MulDiv(h, dpi, 96)};
    AdjustWindowRectExForDpi(&r, style, FALSE, 0, dpi);
    HWND hwnd = CreateWindowExW(cover ? WS_EX_TOPMOST : 0, cls.lpszClassName, name, style,
                                cover ? x : CW_USEDEFAULT, cover ? y : CW_USEDEFAULT,
                                r.right-r.left, r.bottom-r.top, NULL, NULL, module, NULL);
    free(name);
    if (!hwnd) goto failed;
    WindowState *state = calloc(1, sizeof(*state));
    if (!state) { DestroyWindow(hwnd); goto failed; }
    state->hwnd = hwnd;
    state->refs = 1;
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)state);
    if (visible) ShowWindow(hwnd, SW_SHOW);
    return state;
failed:
    snprintf(error, sizeof(error), "cannot create window, Windows error %lu", GetLastError());
    return NULL;
}

HlWindow hl_window_open(const char *title, int32_t w, int32_t h, bool visible) {
    return create(title, 0, 0, w, h, visible, false);
}

HlWindow hl_window_cover(const char *title, int32_t x, int32_t y, int32_t w, int32_t h) {
    return create(title, x, y, w, h, true, true);
}

const char *hl_window_error(void) { return error; }
void hl_window_retain(HlWindow handle) { InterlockedIncrement(&((WindowState *)handle)->refs); }

void hl_window_drop(HlWindow handle) {
    WindowState *state = handle;
    if (InterlockedDecrement(&state->refs)) return;
    SetWindowLongPtrW(state->hwnd, GWLP_USERDATA, 0);
    DestroyWindow(state->hwnd);
    while (state->head) {
        WindowEvent *event = state->head;
        state->head = event->next;
        free(event);
    }
    free(state);
}

bool hl_window_win32(HlWindow handle, void **instance, void **hwnd) {
    *instance = GetModuleHandleW(NULL);
    *hwnd = ((WindowState *)handle)->hwnd;
    return true;
}

int32_t hl_window_poll(HlWindow handle) {
    WindowState *state = handle;
    MSG msg;
    for (int i = 0; i < 128 && PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE); i++) {
        if (msg.message == WM_QUIT) return 3;
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    WindowEvent *event = state->head;
    if (!event) {
        state->current = (WindowEvent){0};
        return 0;
    }
    state->current = *event;
    state->head = event->next;
    if (!state->head) state->tail = NULL;
    free(event);
    return state->current.kind;
}

bool hl_window_resize(HlWindow handle, int32_t w, int32_t h) {
    HWND hwnd = ((WindowState *)handle)->hwnd;
    UINT dpi = GetDpiForWindow(hwnd);
    RECT r = {0, 0, MulDiv(w, dpi, 96), MulDiv(h, dpi, 96)};
    if (w <= 0 || h <= 0 || !AdjustWindowRectExForDpi(&r, GetWindowLongW(hwnd, GWL_STYLE), FALSE, 0, dpi) ||
        !SetWindowPos(hwnd, NULL, 0, 0, r.right-r.left, r.bottom-r.top, SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER)) {
        strcpy(error, "cannot resize window");
        return false;
    }
    return true;
}

int32_t hl_window_dimension(HlWindow handle, int32_t axis) {
    HWND hwnd = ((WindowState *)handle)->hwnd;
    RECT rect;
    if (!GetClientRect(hwnd, &rect)) return -1;
    int value = axis % 2 ? rect.bottom : rect.right;
    return axis < 2 ? MulDiv(value, 96, GetDpiForWindow(hwnd)) : value;
}

bool hl_window_pixels(HlWindow handle, int *w, int *h) {
    *w = hl_window_dimension(handle, 2);
    *h = hl_window_dimension(handle, 3);
    return *w > 0 && *h > 0;
}

bool hl_window_text_input(HlWindow handle, bool enabled) {
    WindowState *state = handle;
    state->typing = enabled;
    state->high = 0;
    return true;
}

bool hl_window_text_input_area(HlWindow handle, int32_t x, int32_t y, int32_t w, int32_t h, int32_t cursor) {
    HWND hwnd = ((WindowState *)handle)->hwnd;
    HIMC context = ImmGetContext(hwnd);
    double scale = density(hwnd);
    COMPOSITIONFORM form = {.dwStyle = CFS_POINT, .ptCurrentPos = {(x+cursor)*scale, (y+h)*scale}};
    bool ok = context && ImmSetCompositionWindow(context, &form);
    if (context) ImmReleaseContext(hwnd, context);
    if (!ok) strcpy(error, "cannot position text input");
    return ok;
}

const char *hl_window_key(HlWindow handle) {
    WindowEvent *event = &((WindowState *)handle)->current;
    return event->kind == 5 || event->kind == 6 ? event->text : "";
}
const char *hl_window_text(HlWindow handle) {
    WindowEvent *event = &((WindowState *)handle)->current;
    return event->kind == 7 || event->kind == 8 ? event->text : "";
}
bool hl_window_control_released(HlWindow handle) { return ((WindowState *)handle)->current.released; }
double hl_window_pointer(HlWindow handle, int32_t axis) {
    WindowEvent *event = &((WindowState *)handle)->current;
    return axis ? event->y : event->x;
}
double hl_window_scale(HlWindow handle) { return density(((WindowState *)handle)->hwnd); }
bool hl_window_suspended(HlWindow handle) { return IsIconic(((WindowState *)handle)->hwnd); }
int32_t hl_window_safe_inset(HlWindow handle, int32_t edge) { return 0; }
int32_t hl_window_edit_start(HlWindow handle) {
    WindowEvent *event = &((WindowState *)handle)->current;
    return event->kind == 8 ? event->edit_start : -1;
}
int32_t hl_window_edit_length(HlWindow handle) {
    WindowEvent *event = &((WindowState *)handle)->current;
    return event->kind == 8 ? event->edit_length : -1;
}
int64_t hl_window_touch_id(HlWindow handle) { return ((WindowState *)handle)->current.finger; }
double hl_window_touch(HlWindow handle, int32_t axis) {
    WindowEvent *event = &((WindowState *)handle)->current;
    return axis == 2 ? event->pressure : hl_window_pointer(handle, axis);
}
