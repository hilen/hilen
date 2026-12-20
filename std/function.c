#include <stdlib.h>
#include <string.h>

#include "function.h"
#include "memory.h"

HILEN_CALL hilen_closure hilen_closure_new(const hilen_closure_type *type) {
    hilen_closure made = {.type = type, .copies = malloc((size_t)type->size)};
    hilen_live++;
    return made;
}

HILEN_CALL hilen_closure hilen_closure_clone(const hilen_closure *closure) {
    if (closure->type == nullptr) {
        return *closure;
    }
    hilen_clones++;
    hilen_closure copy = hilen_closure_new(closure->type);
    if (copy.copies != nullptr) {
        memcpy(copy.copies, closure->copies, (size_t)closure->type->size);
        if (closure->type->clone != nullptr) {
            closure->type->clone(copy.copies);
        }
    }
    return copy;
}

HILEN_CALL void hilen_closure_drop(hilen_closure closure) {
    if (closure.type == nullptr) {
        return;
    }
    if (closure.type->drop != nullptr) {
        closure.type->drop(closure.copies);
    }
    free(closure.copies);
    hilen_live--;
}
