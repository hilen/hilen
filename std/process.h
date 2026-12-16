#ifndef HILEN_PROCESS_H
#define HILEN_PROCESS_H

#include "result.h"

typedef struct Captured {
    uint8_t code;
    Text output;
    Text errors;
} Captured;

typedef struct Result_Captured {
    Result_Case tag;
    union {
        struct { Captured value_0; } Ok;
        struct { Text value_0; } Err;
    } as;
} Result_Captured;

Result_Captured Captured_execute(TextView program, const Array *arguments, TextView folder,
                                 const Array *variables, bool collect);

#endif
