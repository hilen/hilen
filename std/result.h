#ifndef MATH_RESULT_H
#define MATH_RESULT_H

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

typedef enum Result_Text_Case : uint8_t {
    RESULT_TEXT_OK,
    RESULT_TEXT_ERR
} Result_Text_Case;

typedef struct Result_Text {
    Result_Text_Case tag;
    union {
        struct {
            Text value_0;
        } Ok;
        struct {
            Text value_0;
        } Err;
    } as;
} Result_Text;

typedef enum Result_Text_list_Case : uint8_t {
    RESULT_TEXT_LIST_OK,
    RESULT_TEXT_LIST_ERR
} Result_Text_list_Case;

typedef struct Result_Text_list {
    Result_Text_list_Case tag;
    union {
        struct {
            Array value_0;
        } Ok;
        struct {
            Text value_0;
        } Err;
    } as;
} Result_Text_list;

#endif
