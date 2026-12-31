#if defined(_WIN32) && !defined(HILEN_CLIP_WINDOWS_H)
#define HILEN_CLIP_WINDOWS_H
#include <windows.h>
#include <shellapi.h>
#include <shlobj.h>
#include <limits.h>
#ifdef _MSC_VER
#pragma comment(lib, "user32.lib")
#pragma comment(lib, "shell32.lib")
#endif

static UINT clip_format(int kind) {
    if (kind == CLIP_TEXT) return CF_UNICODETEXT;
    if (kind == CLIP_FILES) return CF_HDROP;
    return RegisterClipboardFormatW(L"PNG");
}

static bool clip_utf8(ClipboardData *data, const WCHAR *text, int len) {
    if (!len) return true;
    int count = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text, len, NULL, 0, NULL, NULL);
    if (!count) return false;
    char *bytes = malloc(count);
    if (!bytes) return false;
    bool ok = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text, len, bytes, count, NULL, NULL) == count
        && clip_append(data, bytes, count);
    free(bytes);
    return ok;
}

static bool clip_extract(int kind, HGLOBAL handle, ClipboardData *data) {
    if (kind == CLIP_FILES) {
        UINT count = DragQueryFileW((HDROP)handle, 0xffffffff, NULL, 0);
        for (UINT i = 0; i < count; i++) {
            UINT len = DragQueryFileW((HDROP)handle, i, NULL, 0);
            if (!len || len >= INT_MAX) return false;
            WCHAR *path = calloc(len + 1, sizeof(WCHAR));
            if (!path) return false;
            bool ok = DragQueryFileW((HDROP)handle, i, path, len + 1) == len && clip_utf8(data, path, len + 1);
            free(path);
            if (!ok) return false;
        }
        return count != 0;
    }
    size_t size = GlobalSize(handle);
    const void *ptr = GlobalLock(handle);
    if (!ptr) return false;
    bool ok;
    if (kind == CLIP_TEXT) {
        const WCHAR *text = ptr;
        size_t limit = size / sizeof(WCHAR), len = 0;
        while (len < limit && text[len]) len++;
        ok = len < limit && len <= INT_MAX && clip_utf8(data, text, (int)len);
    } else {
        ok = clip_append(data, ptr, size);
    }
    GlobalUnlock(handle);
    return ok;
}

static HGLOBAL clip_pack(int kind, const uint8_t *bytes, size_t size) {
    size_t offset = kind == CLIP_FILES ? sizeof(DROPFILES) : 0;
    int count = 0;
    size_t total = size;
    if (kind != CLIP_PNG) {
        if (size > INT_MAX) return NULL;
        if (size) {
            count = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, (const char *)bytes, (int)size, NULL, 0);
            if (!count) return NULL;
        }
        total = offset + ((size_t)count + 1) * sizeof(WCHAR);
    }
    HGLOBAL handle = GlobalAlloc(GHND, total);
    if (!handle) return NULL;
    uint8_t *ptr = GlobalLock(handle);
    if (!ptr) {
        GlobalFree(handle);
        return NULL;
    }
    if (kind == CLIP_FILES) {
        DROPFILES *drop = (DROPFILES *)ptr;
        drop->pFiles = sizeof(*drop);
        drop->fWide = TRUE;
    }
    bool ok = true;
    if (kind == CLIP_PNG) memcpy(ptr, bytes, size);
    else if (count) ok = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, (const char *)bytes,
        (int)size, (WCHAR *)(ptr + offset), count) == count;
    GlobalUnlock(handle);
    if (ok) return handle;
    GlobalFree(handle);
    return NULL;
}

static bool clip_load(int kind, ClipboardData *data) {
    UINT format = clip_format(kind);
    if (!format || !OpenClipboard(NULL)) return false;
    HANDLE handle = GetClipboardData(format);
    bool ok = handle && clip_extract(kind, handle, data);
    CloseClipboard();
    return ok;
}

static bool clip_store(int kind, const uint8_t *bytes, size_t size) {
    UINT format = clip_format(kind);
    if (!format) return false;
    HGLOBAL handle = clip_pack(kind, bytes, size);
    if (!handle) return false;
    HWND owner = CreateWindowExW(0, L"STATIC", NULL, 0, 0, 0, 0, 0, HWND_MESSAGE, NULL, NULL, NULL);
    bool ok = false;
    if (owner && OpenClipboard(owner)) {
        ok = EmptyClipboard() && SetClipboardData(format, handle);
        CloseClipboard();
    }
    if (owner) DestroyWindow(owner);
    if (!ok) GlobalFree(handle);
    return ok;
}
#endif
