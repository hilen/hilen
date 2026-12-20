#ifndef HILEN_HEAP_H
#define HILEN_HEAP_H

#include "abi.h"
#include <stddef.h>
#include <stdint.h>

#include "array.h"
#include "option.h"

typedef struct Heap {
    int64_t weak;
    bool live;
    bool moved;
    uint16_t busy;
    alignas(max_align_t) unsigned char value[];
} Heap;

HILEN_CALL Heap *Heap_new(const hilen_type *type, void *value);
HILEN_CALL void Heap_take(Heap *heap);
HILEN_CALL void Heap_drop(Heap *heap, const hilen_type *type);
HILEN_CALL void Heap_stop(const Heap *heap, const char *name);
HILEN_CALL void Heap_clone();
HILEN_CALL Heap *Weak_empty();
HILEN_CALL Heap *Weak_new(const Heap *heap);
HILEN_CALL Option Weak_get(const Heap *heap);
HILEN_CALL void Weak_copy(Heap *heap);
HILEN_CALL void Weak_drop(Heap *heap);
HILEN_CALL bool Weak_alive(const Heap *heap);

#endif
