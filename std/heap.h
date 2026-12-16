#ifndef MATH_HEAP_H
#define MATH_HEAP_H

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

Heap *Heap_new(const math_type *type, void *value);
void Heap_drop(Heap *heap, const math_type *type);
void Heap_stop(const Heap *heap, const char *name);
void Heap_clone();
/* A heap and a `Weak` at an address, for the table of a list of them. A
   heap is never copied, so `Heap_clone_at` stops the program. */
void Heap_clone_at(void *ptr, const math_type *inner);
void Heap_drop_at(void *ptr, const math_type *inner);
void Weak_copy_at(void *ptr, const math_type *inner);
void Weak_drop_at(void *ptr, const math_type *inner);
Heap *Weak_empty();
Heap *Weak_new(const Heap *heap);
Option Weak_get(const Heap *heap);
void Weak_copy(Heap *heap);
void Weak_drop(Heap *heap);
bool Weak_alive(const Heap *heap);

#endif
