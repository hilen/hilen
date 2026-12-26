#ifndef HILEN_RESULT_H
#define HILEN_RESULT_H

#include "abi.h"
#include <stdint.h>

#include "array.h"
#include "text.h"

typedef enum Result_Case : uint8_t {
    RESULT_OK,
    RESULT_ERR
} Result_Case;

typedef struct Result {
    Result_Case tag;
    union {
        struct {
            Text value_0;
        } Err;
    } as;
} Result;

typedef struct Result_Text {
    Result_Case tag;
    union {
        struct {
            Text value_0;
        } Ok;
        struct {
            Text value_0;
        } Err;
    } as;
} Result_Text;

typedef struct Result_Text_list {
    Result_Case tag;
    union {
        struct {
            Array value_0;
        } Ok;
        struct {
            Text value_0;
        } Err;
    } as;
} Result_Text_list;

typedef struct Result_U8_list {
    Result_Case tag;
    union {
        struct { Array value_0; } Ok;
        struct { Text value_0; } Err;
    } as;
} Result_U8_list;

HILEN_CALL Result_Text Text_from_bytes(const Array *bytes);

#endif
