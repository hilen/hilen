#include <stdlib.h>
#include <string.h>

#include "function.h"
#include "memory.h"

math_closure math_closure_new(const math_closure_type *type) {
    math_closure made = {.type = type, .copies = malloc((size_t)type->size)};
    math_live++;
    return made;
}

math_closure math_closure_clone(const math_closure *closure) {
    if (closure->type == nullptr) {
        return *closure;
    }
    math_clones++;
    math_closure copy = math_closure_new(closure->type);
    if (copy.copies != nullptr) {
        memcpy(copy.copies, closure->copies, (size_t)closure->type->size);
        if (closure->type->clone != nullptr) {
            closure->type->clone(copy.copies);
        }
    }
    return copy;
}

void math_closure_drop(math_closure closure) {
    if (closure.type == nullptr) {
        return;
    }
    if (closure.type->drop != nullptr) {
        closure.type->drop(closure.copies);
    }
    free(closure.copies);
    math_live--;
}

void math_closure_clone_at(void *ptr, const math_type *) {
    math_closure *closure = ptr;
    *closure = math_closure_clone(closure);
}

void math_closure_drop_at(void *ptr, const math_type *) {
    math_closure_drop(*(math_closure *)ptr);
}
