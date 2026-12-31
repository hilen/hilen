#define _POSIX_C_SOURCE 200809L
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"
#include "stack.h"

_Atomic int64_t hilen_live = 0;

_Atomic int64_t hilen_clones = 0;
bool hilen_count_heaps = false;

#if defined(__linux__) || defined(__APPLE__)
enum { PAGE_BYTES = 65536, STRIDE = 16, MAX_SLOT = 256 };

typedef struct HeapPage {
    struct HeapPage* prev;
    struct HeapPage* next;
    void* vacant;
    size_t slot;
    size_t used;
    size_t live;
} HeapPage;

// Hilen confines heaps to one thread. Only an empty page can change hands.
static thread_local HeapPage* available[MAX_SLOT / STRIDE] = {};
static _Atomic(HeapPage*) spare = nullptr;

static void insert_page(HeapPage* page) {
    HeapPage** first = &available[page->slot / STRIDE - 1];
    page->prev = nullptr;
    page->next = *first;
    if (*first) (*first)->prev = page;
    *first = page;
}

static void remove_page(HeapPage* page) {
    if (page->prev) page->prev->next = page->next;
    else available[page->slot / STRIDE - 1] = page->next;
    if (page->next) page->next->prev = page->prev;
}

static HeapPage* new_page(size_t slot) {
    void* memory = atomic_exchange(&spare, nullptr);
    if (!memory && posix_memalign(&memory, PAGE_BYTES, PAGE_BYTES)) return nullptr;
    HeapPage* page = memory;
    *page = (HeapPage){.slot = slot, .used = (sizeof(HeapPage) + STRIDE - 1) & ~(size_t)(STRIDE - 1)};
    insert_page(page);
    return page;
}

static HHeap* pool_alloc(size_t size) {
    size_t index = (size - 1) / STRIDE;
    HeapPage* page = available[index];
    if (!page) page = new_page((index + 1) * STRIDE);
    if (!page) return nullptr;
    void* item = page->vacant;
    if (item) {
        memcpy(&page->vacant, item, sizeof page->vacant);
    } else {
        item = (unsigned char*)page + page->used;
        page->used += page->slot;
    }
    page->live++;
    if (!page->vacant && page->used + page->slot > PAGE_BYTES) remove_page(page);
    return item;
}

static void pool_free(HHeap* heap) {
    HeapPage* page = (HeapPage*)((uintptr_t)heap & ~(uintptr_t)(PAGE_BYTES - 1));
    if (!page->vacant && page->used + page->slot > PAGE_BYTES) insert_page(page);
    if (--page->live == 0) {
        remove_page(page);
        HeapPage* empty = nullptr;
        if (!atomic_compare_exchange_strong(&spare, &empty, page)) free(page);
        return;
    }
    memcpy(heap, &page->vacant, sizeof page->vacant);
    page->vacant = heap;
}
#endif

HILEN_CALL HHeap* hilen_heap_alloc(size_t size) {
    HHeap* heap = nullptr;
#if defined(__linux__) || defined(__APPLE__)
    if (size <= MAX_SLOT) heap = pool_alloc(size);
#endif
    bool pooled = heap != nullptr;
    if (!heap) heap = malloc(size);
    if (!heap) hilen_stop("out of memory");
    *heap = (HHeap){.strong = 1, .weak = 1, .alive = true, .pooled = pooled, .counted = hilen_count_heaps};
    if (heap->counted) hilen_live++;
    return heap;
}

HILEN_CALL void hilen_heap_free(HHeap* heap) {
    if (heap->counted) hilen_live--;
#if defined(__linux__) || defined(__APPLE__)
    if (heap->pooled) {
        pool_free(heap);
        return;
    }
#endif
    free(heap);
}

HILEN_CALL void* hilen_storage(size_t count, size_t size) {
    void* data = calloc(count, size);
    if (data) hilen_live++;
    return data;
}

HILEN_CALL void* hilen_resize_storage(void* data, size_t size) {
    if (!size) {
        hilen_drop_storage(data);
        return nullptr;
    }
    if (!data) return hilen_storage(1, size);
    return realloc(data, size);
}

HILEN_CALL void hilen_drop_storage(void* data) {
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
        hilen_count_heaps = true;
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

HILEN_CALL void hilen_report_failure(const char* message, size_t size) {
    pthread_mutex_lock(&handler_lock);
    HilenFailureHandler current = handler;
    handler = (HilenFailureHandler){};
    pthread_mutex_unlock(&handler_lock);
    if (current.invoke) {
        current.invoke(current.context, message, size);
        current.release(current.context);
    }
}

HILEN_CALL void hilen_stop_number(const char* prefix, int64_t value, const char* suffix) {
    char message[96] = {};
    snprintf(message, sizeof message, "%s%lld%s", prefix, (long long)value, suffix);
    hilen_stop(message);
}

HILEN_CALL void hilen_stop(const char* message) {
    hilen_report_failure(message, strlen(message));
    fflush(stdout);
    fprintf(stderr, "error: %s\n", message);
    exit(1);
}

HILEN_CALL void hilen_add_bytes(hilen_bytes* to, const char* bytes, size_t length) {
    if (to->length + length > to->capacity) {
        size_t capacity = to->capacity < 64 ? 64 : to->capacity;
        while (capacity < to->length + length) {
            capacity *= 2;
        }
        char* grown = realloc(to->bytes, capacity);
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
