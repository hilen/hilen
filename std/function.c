#include <stdlib.h>
#include <string.h>

#include "function.h"
#include "memory.h"

math_function math_function_new(const math_function_type *type) {
    math_function made = {type, nullptr};
    if (type->size > 0) {
        made.copies = malloc((size_t)type->size);
        math_live++;
    }
    return made;
}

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
    free(function.copies);
    math_live--;
}

void math_function_clone_at(void *at, const math_type *) {
    math_function *function = at;
    *function = math_function_clone(function);
}

void math_function_drop_at(void *at, const math_type *) {
    math_function_drop(*(math_function *)at);
}
