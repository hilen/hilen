#ifndef MATH_FUNCTION_H
#define MATH_FUNCTION_H

#include <stdint.h>

#include "array.h"

typedef struct {
    /* The code, which takes the value itself first. */
    void *code;
    /* Drops the copies. nullptr when none of them holds a list, a text or a
       function. */
    math_each drop;
    /* The bytes of the copies. */
    int64_t size;
    /* Copies the copies where they stand. nullptr when none of them holds a
       list, a text or a function. */
    math_each clone;
} math_function_type;

typedef struct {
    const math_function_type *type;
    unsigned char copies[];
} math_function;

math_function *math_function_new(const math_function_type *type);
math_function *math_function_clone(const math_function *function);
void math_function_drop(math_function *function);

#endif
