#ifndef HILEN_PROCESS_H
#define HILEN_PROCESS_H

#include "abi.h"
#include <stddef.h>
#include <stdint.h>

#include "result.h"

typedef struct HilenChild HilenChild;

HILEN_CALL HilenChild *hl_child_open(const char *program, const uint8_t *args, size_t count,
                          const uint8_t *vars, size_t size, const uint8_t *places, size_t length,
                          int32_t detached);
HILEN_CALL int32_t hl_child_id(HilenChild *child);
HILEN_CALL int32_t hl_group_send(HilenChild *child, int32_t number);
HILEN_CALL int32_t hl_child_send(HilenChild *child, int32_t number);
HILEN_CALL void hl_child_retain(HilenChild *child);
HILEN_CALL void hl_child_drop(HilenChild *child);
HILEN_CALL int64_t hl_child_read(HilenChild *child, int32_t errors, uint8_t *data, size_t count);
HILEN_CALL int64_t hl_child_write(HilenChild *child, const uint8_t *data, size_t count, int64_t offset);
HILEN_CALL void hl_child_eof(HilenChild *child);
HILEN_CALL int32_t hl_child_signal(HilenChild *child, int32_t force);
HILEN_CALL int32_t hl_child_poll(HilenChild *child);
HILEN_CALL const char *hl_child_error();
HILEN_CALL char *hl_filter(const char *program, const char *operation, const uint8_t *input, size_t count);
HILEN_CALL void hl_filter_free(char *value);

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

HILEN_CALL Result_Captured Captured_execute(TextView program, const Array *arguments, TextView folder,
                                 const Array *variables, int32_t collect);

#endif
