#include <string.h>

#include "process.h"

#ifdef HILEN_MOBILE
static const char *const NO_PROGRAMS = "iOS cannot start child processes";
#else
static const char *const NO_PROGRAMS = "a browser cannot start programs";
#endif

Result_Captured Captured_execute(TextView program, const Array *arguments, TextView folder,
                                 const Array *variables, int32_t collect) {
    Text reason = Text_of_c("cannot run ");
    Text_add_assign(&reason, program);
    Text_add_assign_bytes(&reason, ": ", 2);
    Text_add_assign_bytes(&reason, NO_PROGRAMS, (int64_t)strlen(NO_PROGRAMS));
    return (Result_Captured){ .tag = RESULT_ERR, .as.Err = { reason } };
}

const char *hl_child_error() { return NO_PROGRAMS; }

HilenChild *hl_child_open(const char *program, const uint8_t *args, size_t count,
                          const uint8_t *vars, size_t size, const uint8_t *places, size_t length,
                          int32_t detached) {
    return nullptr;
}

// No child ever starts, so nothing can call the functions that take one.
void hl_child_retain(HilenChild *child) {}
void hl_child_drop(HilenChild *child) {}
int32_t hl_child_id(HilenChild *child) { return 0; }
int64_t hl_child_read(HilenChild *child, int32_t errors, uint8_t *data, size_t count) { return -1; }
int64_t hl_child_write(HilenChild *child, const uint8_t *data, size_t count, int64_t offset) { return -1; }
void hl_child_eof(HilenChild *child) {}
int32_t hl_child_signal(HilenChild *child, int32_t force) { return -1; }
int32_t hl_child_send(HilenChild *child, int32_t number) { return -1; }
int32_t hl_group_send(HilenChild *child, int32_t number) { return -1; }
int32_t hl_child_poll(HilenChild *child) { return -1; }

HILEN_CALL char *hl_filter(const char *program, const char *operation, const uint8_t *input, size_t count) {
    return NULL;
}
HILEN_CALL void hl_filter_free(char *value) {}
