#ifndef HILEN_CLIP_LINUX_H
#define HILEN_CLIP_LINUX_H
#ifdef __linux__
#include <poll.h>
#include <pthread.h>
#include <errno.h>

static bool clip_wait(struct pollfd *fd, int timeout) {
    int result;
    do result = poll(fd, 1, timeout); while (result < 0 && errno == EINTR);
    return result > 0 && (fd->revents & fd->events);
}

static bool clip_start(void *(*entry)(void *), void *context) {
    pthread_t thread;
    if (pthread_create(&thread, NULL, entry, context)) return false;
    pthread_detach(thread);
    return true;
}

#include "clip_x11.h"
#include "clip_wayland.h"

static bool clip_transfer(int kind, bool sending, ClipboardData *data) {
    const char *type = kind == CLIP_FILES ? "text/uri-list" : kind == CLIP_PNG ? "image/png" : "text/plain;charset=utf-8";
    const char *display = getenv("WAYLAND_DISPLAY");
    if (display && *display) return clip_wayland_transfer(display, kind, type, sending, data);
    if (getenv("DISPLAY")) return clip_x_transfer(kind, type, sending, data);
    return false;
}

static bool clip_uris(ClipboardData *out, const uint8_t *paths, size_t size) {
    const char hex[] = "0123456789ABCDEF";
    for (size_t i = 0; i < size; i++) {
        if (!i || !paths[i-1]) {
            if (paths[i] != '/' || !clip_append(out, "file://", 7)) return false;
        }
        uint8_t c = paths[i];
        if (!c) {
            if (!clip_append(out, "\r\n", 2)) return false;
        } else if ((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
                   (c >= '0' && c <= '9') || strchr("/-._~", c)) {
            if (!clip_append(out, &c, 1)) return false;
        } else {
            char escape[] = {'%', hex[c >> 4], hex[c & 15]};
            if (!clip_append(out, escape, 3)) return false;
        }
    }
    return true;
}

static int clip_hex(uint8_t c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static bool clip_paths(ClipboardData *out, const uint8_t *uris, size_t size) {
    size_t i = 0;
    while (i < size) {
        size_t start = i;
        while (i < size && uris[i] != '\r' && uris[i] != '\n') i++;
        size_t end = i++;
        if (start == end || uris[start] == '#') continue;
        if (end - start >= 8 && !memcmp(uris + start, "file:///", 8)) start += 7;
        else if (end - start >= 17 && !memcmp(uris + start, "file://localhost/", 17)) start += 16;
        else continue;
        while (start < end) {
            uint8_t c = uris[start++];
            if (c == '%') {
                if (end - start < 2) return false;
                int a = clip_hex(uris[start++]), b = clip_hex(uris[start++]);
                if (a < 0 || b < 0) return false;
                c = a * 16 + b;
            }
            if (!c || !clip_append(out, &c, 1)) return false;
        }
        if (!clip_append(out, "", 1)) return false;
    }
    return out->size != 0;
}

static bool clip_load(int kind, ClipboardData *data) {
    if (kind != CLIP_FILES) return clip_transfer(kind, false, data);
    ClipboardData uris = {0};
    bool ok = clip_transfer(kind, false, &uris) && clip_paths(data, uris.bytes, uris.size);
    free(uris.bytes);
    return ok;
}

static bool clip_store(int kind, const uint8_t *bytes, size_t size) {
    ClipboardData data = {(uint8_t *)bytes, size, size};
    if (kind != CLIP_FILES) return clip_transfer(kind, true, &data);
    ClipboardData uris = {0};
    bool ok = clip_uris(&uris, bytes, size) && clip_transfer(kind, true, &uris);
    free(uris.bytes);
    return ok;
}
#endif
#endif
