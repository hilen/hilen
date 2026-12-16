#ifndef HILEN_OPTION_H
#define HILEN_OPTION_H

#include <stdint.h>

typedef enum Option_Case : uint8_t {
    OPTION_SOME,
    OPTION_NONE
} Option_Case;

typedef struct Option {
    Option_Case tag;
    void *value;
} Option;

typedef struct Option_F64 {
    Option_Case tag;
    union {
        struct {
            double value_0;
        } Some;
    } as;
} Option_F64;

typedef struct Option_I64 {
    Option_Case tag;
    union {
        struct {
            int64_t value_0;
        } Some;
    } as;
} Option_I64;

#endif
