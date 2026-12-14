#ifndef MATH_RESULT_H
#define MATH_RESULT_H

#include <stdint.h>

#include "array.h"
#include "text.h"

/* A `Result` whose `Ok` holds no value. */
typedef struct Result {
    uint8_t tag;
    union {
        struct {
            Text _0;
        } Err;
    } as;
} Result;

typedef struct Result_Text {
    uint8_t tag;
    union {
        struct {
            Text _0;
        } Ok;
        struct {
            Text _0;
        } Err;
    } as;
} Result_Text;

typedef struct Result_Text_list {
    uint8_t tag;
    union {
        struct {
            Array _0;
        } Ok;
        struct {
            Text _0;
        } Err;
    } as;
} Result_Text_list;

#endif
