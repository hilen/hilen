#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "callbacks.h"
#include "core.h"
#include "memory.h"
#include "number.h"
#include "print.h"

enum { HILEN_STDOUT, HILEN_TEXT, HILEN_STDERR };
enum { HILEN_KEPT_BYTES = 65536 };

typedef struct hilen_level {
    hilen_bytes bytes;
    int to;
    size_t holds;
} hilen_level;

static thread_local hilen_level hilen_base = {};
static thread_local hilen_level* hilen_levels = nullptr;
static thread_local size_t hilen_depth = 0;
static thread_local size_t hilen_capacity = 0;
static thread_local char hilen_held[4096] = {};
static thread_local size_t hilen_held_length = 0;
static thread_local int hilen_held_to = HILEN_STDOUT;

static hilen_level* hilen_top() {
    return hilen_depth > 0 ? &hilen_levels[hilen_depth - 1] : &hilen_base;
}

static void hilen_write(const char* bytes, size_t length, int to) {
    hl_write(to == HILEN_STDERR ? HILEN_STREAM_ERRORS : HILEN_STREAM_OUTPUT, bytes, length);
}

static void hilen_held_flush() {
    if (hilen_held_length > 0) {
        hilen_write(hilen_held, hilen_held_length, hilen_held_to);
        hilen_held_length = 0;
    }
}

static void hilen_level_push(int to) {
    if (to != HILEN_TEXT) {
        hilen_held_flush();
    }
    if (hilen_depth == hilen_capacity) {
        size_t capacity = hilen_capacity < 4 ? 4 : hilen_capacity * 2;
        hilen_level* grown = realloc(hilen_levels, capacity * sizeof *grown);
        if (grown == nullptr) {
            hilen_stop("out of memory");
        }
        memset(grown + hilen_capacity, 0, (capacity - hilen_capacity) * sizeof *grown);
        hilen_levels = grown;
        hilen_capacity = capacity;
    }
    hilen_level* level = &hilen_levels[hilen_depth++];
    level->to = to;
    level->bytes.length = 0;
    level->holds = 0;
}

static void hilen_level_pop() {
    hilen_level* level = &hilen_levels[--hilen_depth];
    if (level->to != HILEN_TEXT) {
        hilen_held_flush();
    }
    if (level->bytes.capacity > HILEN_KEPT_BYTES) {
        free(level->bytes.bytes);
        level->bytes = (hilen_bytes){};
    }
}

HILEN_CALL void hilen_print_bytes(const char* bytes, size_t length) {
    hilen_level* level = hilen_top();
    if (level->to == HILEN_TEXT) {
        hilen_add_bytes(&level->bytes, bytes, length);
        return;
    }
    if (level->holds == 0) {
        hilen_write(bytes, length, level->to);
        return;
    }
    if (hilen_held_length + length > sizeof hilen_held) {
        hilen_held_flush();
        if (length > sizeof hilen_held / 2) {
            hilen_write(bytes, length, level->to);
            return;
        }
    }
    memcpy(hilen_held + hilen_held_length, bytes, length);
    hilen_held_length += length;
    hilen_held_to = level->to;
}

HILEN_CALL void hilen_print_hold() {
    hilen_top()->holds++;
}

HILEN_CALL void hilen_print_release() {
    hilen_level* level = hilen_top();
    level->holds--;
    if (level->holds == 0) {
        hilen_held_flush();
    }
}

HILEN_CALL void hilen_print_begin() {
    hilen_level_push(HILEN_TEXT);
}

HILEN_CALL Text hilen_print_end() {
    hilen_level* level = &hilen_levels[hilen_depth - 1];
    Text text = Text_new(level->bytes.bytes, (int64_t)level->bytes.length);
    hilen_level_pop();
    return text;
}

HILEN_CALL void hilen_print_pause() {
    hilen_level_push(HILEN_STDOUT);
}

HILEN_CALL void hilen_print_resume() {
    hilen_level_pop();
}

HILEN_CALL void hilen_print_error_begin() {
    hilen_held_flush();
    hl_flush(HILEN_STREAM_OUTPUT);
    hilen_level_push(HILEN_STDERR);
}

HILEN_CALL void hilen_print_error_end() {
    hilen_level_pop();
}

HILEN_CALL void hilen_print_worker_end() {
    hilen_held_flush();
    for (size_t i = 0; i < hilen_capacity; i++) {
        free(hilen_levels[i].bytes.bytes);
    }
    free(hilen_levels);
}
