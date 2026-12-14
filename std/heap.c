#include <stdio.h>
#include <string.h>

#include "heap.h"
#include "memory.h"

/* A new heap that the value at `value` moves into. */
Heap *Heap_new(const math_type *type, void *value) {
    Heap *heap = math_take(sizeof(Heap) + (size_t)type->size);
    heap->weak = 0;
    heap->live = true;
    heap->moved = false;
    heap->busy = 0;
    heap->size = (uint32_t)type->size;
    memcpy(heap->value, value, (size_t)type->size);
    math_live++;
    return heap;
}

static void math_heap_free(Heap *heap) {
    math_give(heap, sizeof(Heap) + heap->size);
    math_live--;
}

/* The owner drops the heap and its value. The value can hold the last
   `Weak` to its own block, so the block is held by 1 more `Weak` while the
   value goes. */
void Heap_drop(Heap *heap, const math_type *type) {
    if (heap == nullptr) {
        return;
    }
    heap->live = false;
    heap->weak++;
    if (type->release != nullptr) {
        type->release(heap->value);
    }
    if (--heap->weak == 0) {
        math_heap_free(heap);
    }
}

Heap *Weak_empty() {
    return nullptr;
}

/* The count of the `Weak` values of a block is no part of the value, so
   the heap is only read. */
Heap *Weak_new(const Heap *heap) {
    Heap *block = (Heap *)heap;
    block->weak++;
    return block;
}

/* The address of the value, or `None` when the `Weak` is empty or the
   value is gone. */
Option Weak_get(const Heap *heap) {
    if (heap == nullptr || !heap->live) {
        return (Option){.tag = 1};
    }
    return (Option){.tag = 0, .value = (void *)heap->value};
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

/* 1 when the `Weak` is not empty and the value it points to is there. */
bool Weak_alive(const Heap *heap) {
    return heap != nullptr && heap->live;
}

/* Stops the program at a use of a heap that cannot be used now. `name`
   is the type of its value as the source writes it. */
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

/* The code generator never copies a heap. A copy would give its value 2
   owners, so this stops the program in place of one. */
void Heap_clone() {
    math_stop("a heap was copied, which the checker should have refused");
}

