#ifndef MATH_OPTION_H
#define MATH_OPTION_H

#include <stdint.h>

/* An element of an array or a dictionary, which C knows only by its
   address: `Some` holds the address, and tag 1 is `None`. */
typedef struct {
    uint8_t tag;
    void *value;
} Option;

typedef struct Option_R Option_R;
typedef struct Option_Z Option_Z;

struct Option_R {
    uint8_t tag;
    union {
        struct {
            double _0;
        } Some;
    } as;
};

struct Option_Z {
    uint8_t tag;
    union {
        struct {
            int64_t _0;
        } Some;
    } as;
};

#endif
