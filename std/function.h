#ifndef MATH_FUNCTION_H
#define MATH_FUNCTION_H

#include <stdint.h>

#include "array.h"

typedef struct math_function_type {
    void *code;
    math_each drop;
    int64_t size;
    math_each clone;
} math_function_type;

typedef struct math_function {
    const math_function_type *type;
    unsigned char *copies;
} math_function;

math_function math_function_new(const math_function_type *type);
math_function math_function_clone(const math_function *function);
void math_function_drop(math_function function);
/* A function value at an address, for the table of a list of them. */
void math_function_clone_at(void *at, const math_type *inner);
void math_function_drop_at(void *at, const math_type *inner);

#endif
