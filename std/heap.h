#ifndef MATH_HEAP_H
#define MATH_HEAP_H

#include <stdint.h>

#include "array.h"
#include "option.h"

/* The code generator reads these fields by their places, so their order
   stays. */
typedef struct Heap {
    int64_t weak;
    bool live;
    bool moved;
    uint16_t busy;
    /* The bytes of the value. */
    uint32_t size;
    unsigned char value[];
} Heap;

Heap *Heap_new(const math_type *type, void *value);
void Heap_drop(Heap *heap, const math_type *type);
void Heap_stop(const Heap *heap, const char *name);
void Heap_clone();
Heap *Weak_empty();
Heap *Weak_new(const Heap *heap);
Option Weak_get(const Heap *heap);
void Weak_copy(Heap *heap);
void Weak_drop(Heap *heap);
bool Weak_alive(const Heap *heap);

#endif
