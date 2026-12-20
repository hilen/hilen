#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "heap.h"
#include "memory.h"

HILEN_CALL Heap *Heap_new(const hilen_type *type, void *value) {
    Heap *heap = malloc(sizeof(Heap) + (size_t)type->size);
    heap->weak = 0;
    heap->live = true;
    heap->moved = false;
    heap->busy = 0;
    memcpy(heap->value, value, (size_t)type->size);
    hilen_live++;
    return heap;
}

static void hilen_heap_free(Heap *heap) {
    free(heap);
    hilen_live--;
}

HILEN_CALL void Heap_take(Heap *heap) {
    heap->live = false;
    if (heap->weak == 0) {
        hilen_heap_free(heap);
    }
}

HILEN_CALL void Heap_drop(Heap *heap, const hilen_type *type) {
    if (heap == nullptr) {
        return;
    }
    heap->live = false;
    heap->weak++;
    if (type->release != nullptr) {
        type->release(heap->value, type->inner);
    }
    if (--heap->weak == 0) {
        hilen_heap_free(heap);
    }
}

HILEN_CALL Heap *Weak_empty() {
    return nullptr;
}

HILEN_CALL Heap *Weak_new(const Heap *heap) {
    Heap *block = (Heap *)heap;
    block->weak++;
    return block;
}

HILEN_CALL Option Weak_get(const Heap *heap) {
    if (heap == nullptr || !heap->live) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = (void *)heap->value};
}

HILEN_CALL void Weak_copy(Heap *heap) {
    if (heap != nullptr) {
        heap->weak++;
    }
}

HILEN_CALL void Weak_drop(Heap *heap) {
    if (heap == nullptr) {
        return;
    }
    if (--heap->weak == 0 && !heap->live) {
        hilen_heap_free(heap);
    }
}

HILEN_CALL bool Weak_alive(const Heap *heap) {
    return heap != nullptr && heap->live;
}

HILEN_CALL void Heap_stop(const Heap *heap, const char *name) {
    char message[256] = {};
    if (heap == nullptr) {
        snprintf(message, sizeof message, "this `Weak<%s>` is empty", name);
    } else if (!heap->live) {
        snprintf(message, sizeof message, "the `%s` of this `Weak` is gone", name);
    } else if (heap->moved) {
        snprintf(message, sizeof message, "this `%s` is in use by a changing method", name);
    } else {
        snprintf(message, sizeof message,
                 "this `%s` is in use by a loop or a call, so it cannot change now", name);
    }
    hilen_stop(message);
}

HILEN_CALL void Heap_clone() {
    hilen_stop("a heap was copied, which the checker should have refused");
}
