#ifndef MATH_OPTION_H
#define MATH_OPTION_H

#include <stdint.h>

typedef struct Option {
    uint8_t tag;
    void *value;
} Option;

typedef struct Option_R {
    uint8_t tag;
    union {
        struct {
            double value_0;
        } Some;
    } as;
} Option_R;

typedef struct Option_Z {
    uint8_t tag;
    union {
        struct {
            int64_t value_0;
        } Some;
    } as;
} Option_Z;

#endif
