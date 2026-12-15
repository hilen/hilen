#ifndef MATH_OPTION_H
#define MATH_OPTION_H

#include <stdint.h>

typedef enum Option_Case : uint8_t {
    OPTION_SOME,
    OPTION_NONE
} Option_Case;

typedef struct Option {
    Option_Case tag;
    void *value;
} Option;

typedef enum Option_R_Case : uint8_t {
    OPTION_R_SOME,
    OPTION_R_NONE
} Option_R_Case;

typedef struct Option_R {
    Option_R_Case tag;
    union {
        struct {
            double value_0;
        } Some;
    } as;
} Option_R;

typedef enum Option_Z_Case : uint8_t {
    OPTION_Z_SOME,
    OPTION_Z_NONE
} Option_Z_Case;

typedef struct Option_Z {
    Option_Z_Case tag;
    union {
        struct {
            int64_t value_0;
        } Some;
    } as;
} Option_Z;

#endif
