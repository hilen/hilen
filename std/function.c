#include <string.h>

#include "function.h"
#include "memory.h"

/* Functions as values. A value of Math holds the address of a Closure: its
   table, and a copy of each name of the code around the function that the
   function uses. Only that value owns it and frees it. */

/* A new function value with room for the copies its table says, which the
   caller fills. */
math_function *math_function_new(const math_function_type *type) {
    math_function *closure = math_take(sizeof(math_function) + (size_t)type->size);
    closure->type = type;
    math_live++;
    return closure;
}

/* A copy of a function value, whose copies are copies too. */
math_function *math_function_clone(const math_function *closure) {
    if (closure == nullptr) {
        return nullptr;
    }
    math_clones++;
    math_function *copy = math_function_new(closure->type);
    memcpy(copy->copies, closure->copies, (size_t)closure->type->size);
    if (closure->type->clone != nullptr) {
        closure->type->clone(copy->copies);
    }
    return copy;
}

void math_function_drop(math_function *closure) {
    if (closure == nullptr) {
        return;
    }
    if (closure->type->drop != nullptr) {
        closure->type->drop(closure->copies);
    }
    math_give(closure, sizeof(math_function) + (size_t)closure->type->size);
    math_live--;
}

