#ifndef MATH_RESULT_H
#define MATH_RESULT_H

#include <stdint.h>

#include "array.h"
#include "text.h"

typedef struct Result Result;
typedef struct Result_Text Result_Text;
typedef struct Result_Text_list Result_Text_list;

/* A `Result` whose `Ok` holds no value. */
struct Result {
    uint8_t tag;
    union {
        struct {
            Text *_0;
        } Err;
    } as;
};

struct Result_Text {
    uint8_t tag;
    union {
        struct {
            Text *_0;
        } Ok;
        struct {
            Text *_0;
        } Err;
    } as;
};

struct Result_Text_list {
    uint8_t tag;
    union {
        struct {
            Array *_0;
        } Ok;
        struct {
            Text *_0;
        } Err;
    } as;
};

#endif
