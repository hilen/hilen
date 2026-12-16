#include "callbacks.h"
#include "dictionary.h"
#include "function.h"
#include "heap.h"
#include "number.h"
#include "print.h"
#include "text.h"

#define ELEMENT(name, type, action) \
    void name(void *ptr, const math_type *) { \
        type *value = ptr; \
        action; \
    }

#define NESTED(name, type, action) \
    void name(void *ptr, const math_type *inner) { \
        type *value = ptr; \
        action; \
    }

ELEMENT(Text_clone_callback, Text, *value = Text_clone(value->view))
ELEMENT(Text_drop_callback, Text, Text_drop(*value))
ELEMENT(math_write_text_callback, Text, math_print_quoted(value->view))

bool Text_same_callback(const void *first, const void *second) {
    const Text *one = first;
    const Text *other = second;
    return Text_eq(one->view, other->view);
}

uint64_t Text_hash_callback(const void *ptr) {
    const Text *text = ptr;
    return Text_hash(text->view);
}

NESTED(Array_clone_callback, Array, *value = Array_clone(value, inner))
NESTED(Array_drop_callback, Array, Array_drop(*value, inner))
NESTED(Array_write_callback, Array, Array_write(*value, inner))
NESTED(Dictionary_clone_callback, Dictionary, *value = Dictionary_clone(value, inner))
NESTED(Dictionary_drop_callback, Dictionary, Dictionary_drop(*value, inner))
NESTED(Dictionary_write_callback, Dictionary, Dictionary_write(*value, inner))

void Heap_clone_callback(void *, const math_type *) {
    Heap_clone();
}

NESTED(Heap_drop_callback, Heap *, Heap_drop(*value, inner))
ELEMENT(Weak_copy_callback, Heap *, Weak_copy(*value))
ELEMENT(Weak_drop_callback, Heap *, Weak_drop(*value))
ELEMENT(math_closure_clone_callback, math_closure, *value = math_closure_clone(value))
ELEMENT(math_closure_drop_callback, math_closure, math_closure_drop(*value))

ELEMENT(math_write_int8_callback, int8_t, math_print_int64(*value))
ELEMENT(math_write_int16_callback, int16_t, math_print_int64(*value))
ELEMENT(math_write_int32_callback, int32_t, math_print_int64(*value))
ELEMENT(math_write_int64_callback, int64_t, math_print_int64(*value))
ELEMENT(math_write_int128_callback, __int128,
        math_print_int128((uint64_t)*value, (uint64_t)(*value >> 64), 1))
ELEMENT(math_write_uint8_callback, uint8_t, math_print_uint64(*value))
ELEMENT(math_write_uint16_callback, uint16_t, math_print_uint64(*value))
ELEMENT(math_write_uint32_callback, uint32_t, math_print_uint64(*value))
ELEMENT(math_write_uint64_callback, uint64_t, math_print_uint64(*value))
ELEMENT(math_write_uint128_callback, math_uint128,
        math_print_int128((uint64_t)*value, (uint64_t)(*value >> 64), 0))
ELEMENT(math_write_double_callback, double, math_print_double(*value))
ELEMENT(math_write_float_callback, float, math_print_float(*value))
ELEMENT(math_write_bool_callback, bool, math_print_bool(*value))
