#ifndef MATH_FUNCTION_H
#define MATH_FUNCTION_H

#include <stdint.h>

#include "array.h"

typedef struct math_closure_type {
    void (*code)(void);
    math_each drop;
    int64_t size;
    math_each clone;
} math_closure_type;

typedef struct math_closure {
    /* A null type selects the plain function in a mixed signature. */
    const math_closure_type *type;
    union {
        void (*function)(void);
        unsigned char *copies;
    };
} math_closure;

math_closure math_closure_new(const math_closure_type *type);
math_closure math_closure_clone(const math_closure *closure);
void math_closure_drop(math_closure closure);

void math_closure_clone_at(void *ptr, const math_type *inner);
void math_closure_drop_at(void *ptr, const math_type *inner);

#endif
