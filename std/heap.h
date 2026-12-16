#ifndef HILEN_HEAP_H
#define HILEN_HEAP_H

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

Heap *Heap_new(const hilen_type *type, void *value);
void Heap_take(Heap *heap);
void Heap_drop(Heap *heap, const hilen_type *type);
void Heap_stop(const Heap *heap, const char *name);
void Heap_clone();
Heap *Weak_empty();
Heap *Weak_new(const Heap *heap);
Option Weak_get(const Heap *heap);
void Weak_copy(Heap *heap);
void Weak_drop(Heap *heap);
bool Weak_alive(const Heap *heap);

#endif
