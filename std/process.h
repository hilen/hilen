#ifndef HILEN_PROCESS_H
#define HILEN_PROCESS_H

#include <pthread.h>
#include <sys/types.h>

#include "result.h"

typedef struct HilenChild {
    _Atomic size_t refs;
    pthread_mutex_t lock;
    pid_t pid, original;
    bool detached;
    int input;
    int output;
    int errors;
    int code;
} HilenChild;

HilenChild *hl_child_open(const char *program, const uint8_t *args, size_t count,
                          const char *folder, const uint8_t *vars, size_t size,
                          const char *input, const char *output, const char *errors, bool detached);
int32_t hl_child_id(HilenChild *child);
int32_t hl_group_send(HilenChild *child, int32_t number);
int32_t hl_child_send(HilenChild *child, int32_t number);
void hl_child_retain(HilenChild *child);
void hl_child_drop(HilenChild *child);
int64_t hl_child_read(HilenChild *child, bool errors, uint8_t *data, size_t count);
int64_t hl_child_write(HilenChild *child, const uint8_t *data, size_t count, int64_t offset);
void hl_child_eof(HilenChild *child);
int32_t hl_child_signal(HilenChild *child, bool force);
int32_t hl_child_poll(HilenChild *child);
const char *hl_child_error();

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
