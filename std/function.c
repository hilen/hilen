#include <string.h>

#include "function.h"
#include "memory.h"

/* A new function value with memory for the copies its table says, which the
   caller fills. */
math_function math_function_new(const math_function_type *type) {
    math_function made = {type, nullptr};
    if (type->size > 0) {
        made.copies = math_take((size_t)type->size);
        math_live++;
    }
    return made;
}

/* A copy of a function value, whose copies are copies too. */
math_function math_function_clone(const math_function *function) {
    if (function->type == nullptr) {
        return *function;
    }
    math_clones++;
    math_function copy = math_function_new(function->type);
    if (copy.copies != nullptr) {
        memcpy(copy.copies, function->copies, (size_t)function->type->size);
        if (function->type->clone != nullptr) {
            function->type->clone(copy.copies);
        }
    }
    return copy;
}

void math_function_drop(math_function function) {
    if (function.copies == nullptr) {
        return;
    }
    if (function.type->drop != nullptr) {
        function.type->drop(function.copies);
    }
    math_give(function.copies, (size_t)function.type->size);
    math_live--;
}
