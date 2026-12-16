#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "heap.h"
#include "memory.h"

Heap *Heap_new(const math_type *type, void *value) {
    Heap *heap = malloc(sizeof(Heap) + (size_t)type->size);
    heap->weak = 0;
    heap->live = true;
    heap->moved = false;
    heap->busy = 0;
    memcpy(heap->value, value, (size_t)type->size);
    math_live++;
    return heap;
}

static void math_heap_free(Heap *heap) {
    free(heap);
    math_live--;
}

void Heap_drop(Heap *heap, const math_type *type) {
    if (heap == nullptr) {
        return;
    }
    heap->live = false;
    heap->weak++;
    if (type->release != nullptr) {
        type->release(heap->value, type->inner);
    }
    if (--heap->weak == 0) {
        math_heap_free(heap);
    }
}

Heap *Weak_empty() {
    return nullptr;
}

Heap *Weak_new(const Heap *heap) {
    Heap *block = (Heap *)heap;
    block->weak++;
    return block;
}

Option Weak_get(const Heap *heap) {
    if (heap == nullptr || !heap->live) {
        return (Option){.tag = OPTION_NONE};
    }
    return (Option){.tag = OPTION_SOME, .value = (void *)heap->value};
}

void Weak_copy(Heap *heap) {
    if (heap != nullptr) {
        heap->weak++;
    }
}

void Weak_drop(Heap *heap) {
    if (heap == nullptr) {
        return;
    }
    if (--heap->weak == 0 && !heap->live) {
        math_heap_free(heap);
    }
}

bool Weak_alive(const Heap *heap) {
    return heap != nullptr && heap->live;
}

void Heap_stop(const Heap *heap, const char *name) {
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
    math_stop(message);
}

void Heap_clone() {
    math_stop("a heap was copied, which the checker should have refused");
}

void Heap_clone_at(void *, const math_type *) {
    Heap_clone();
}

void Heap_drop_at(void *ptr, const math_type *inner) {
    Heap_drop(*(Heap **)ptr, inner);
}

void Weak_copy_at(void *ptr, const math_type *) {
    Weak_copy(*(Heap **)ptr);
}

void Weak_drop_at(void *ptr, const math_type *) {
    Weak_drop(*(Heap **)ptr);
}
