#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"
#include "stack.h"

_Atomic int64_t hilen_live = 0;

_Atomic int64_t hilen_clones = 0;

HILEN_CALL void *hilen_storage(size_t count, size_t size) {
    void *data = calloc(count, size);
    if (data) hilen_live++;
    return data;
}

HILEN_CALL void *hilen_resize_storage(void *data, size_t size) {
    if (!size) {
        hilen_drop_storage(data);
        return nullptr;
    }
    if (!data) return hilen_storage(1, size);
    return realloc(data, size);
}

HILEN_CALL void hilen_drop_storage(void *data) {
    if (data) {
        hilen_live--;
        free(data);
    }
}

static void hilen_tell_live() {
    fprintf(stderr, "lists left: %lld\n", (long long)hilen_live);
}

static void hilen_tell_clones() {
    fprintf(stderr, "clones: %lld\n", (long long)hilen_clones);
}

__attribute__((constructor)) static void hilen_watch() {
    hilen_stack_watch();
    if (getenv("HILEN_LISTS") != nullptr) {
        atexit(hilen_tell_live);
    }
    if (getenv("HILEN_CLONES") != nullptr) {
        atexit(hilen_tell_clones);
    }
}

static pthread_mutex_t handler_lock = PTHREAD_MUTEX_INITIALIZER;
static HilenFailureHandler handler = {};

static void clear_handler() {
    hilen_set_failure_handler((HilenFailureHandler){});
}

HILEN_CALL void hilen_set_failure_handler(HilenFailureHandler next) {
    static bool registered = false;
    pthread_mutex_lock(&handler_lock);
    if (!registered) {
        atexit(clear_handler);
        registered = true;
    }
    HilenFailureHandler previous = handler;
    handler = next;
    pthread_mutex_unlock(&handler_lock);
    if (previous.release) previous.release(previous.context);
}

HILEN_CALL void hilen_report_failure(const char *message, size_t size) {
    pthread_mutex_lock(&handler_lock);
    HilenFailureHandler current = handler;
    handler = (HilenFailureHandler){};
    pthread_mutex_unlock(&handler_lock);
    if (current.invoke) {
        current.invoke(current.context, message, size);
        current.release(current.context);
    }
}

HILEN_CALL void hilen_stop(const char *message) {
    hilen_report_failure(message, strlen(message));
    fflush(stdout);
    fprintf(stderr, "error: %s\n", message);
    exit(1);
}

HILEN_CALL void hilen_add_bytes(hilen_bytes *to, const char *bytes, size_t length) {
    if (to->length + length > to->capacity) {
        size_t capacity = to->capacity < 64 ? 64 : to->capacity;
        while (capacity < to->length + length) {
            capacity *= 2;
        }
        char *grown = realloc(to->bytes, capacity);
        if (grown == nullptr) {
            hilen_stop("out of memory");
        }
        to->bytes = grown;
        to->capacity = capacity;
    }
    if (length > 0) {
        memcpy(to->bytes + to->length, bytes, length);
    }
    to->length += length;
}
