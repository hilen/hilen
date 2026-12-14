#ifndef MATH_FUNCTION_H
#define MATH_FUNCTION_H

#include <stdint.h>

#include "array.h"

typedef struct math_function_type {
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

/* A function value: its table and the copies of the names of the code around
   it that it uses, which it owns. */
typedef struct math_function {
    /* Never null in a function value, null is the `None` of an optional
       one. */
    const math_function_type *type;
    /* Null when the table has no bytes of copies. */
    unsigned char *copies;
} math_function;

math_function math_function_new(const math_function_type *type);
math_function math_function_clone(const math_function *function);
void math_function_drop(math_function function);

#endif
