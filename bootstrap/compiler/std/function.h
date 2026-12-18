#ifndef HILEN_FUNCTION_H
#define HILEN_FUNCTION_H

#include <stdint.h>

#include "array.h"

typedef struct hilen_closure_type {
    void (*code)(void);
    hilen_each drop;
    int64_t size;
    hilen_each clone;
} hilen_closure_type;

typedef struct hilen_closure {
    /* A null type selects the plain function in a mixed signature. */
    const hilen_closure_type *type;
    union {
        void (*function)(void);
        unsigned char *copies;
    };
} hilen_closure;

hilen_closure hilen_closure_new(const hilen_closure_type *type);
hilen_closure hilen_closure_clone(const hilen_closure *closure);
void hilen_closure_drop(hilen_closure closure);

#endif
