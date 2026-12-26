#ifndef HILEN_SYSTEM_H
#define HILEN_SYSTEM_H

#include "abi.h"
#include <stdint.h>

#include "result.h"
#include "text.h"

[[noreturn]] HILEN_CALL void hilen_fail(const char *message);
[[noreturn]] HILEN_CALL void hilen_fail_text(TextView text);
HILEN_CALL void hilen_refuse_null(const void *address, const char *function);
HILEN_CALL Text hilen_env(TextView name);
HILEN_CALL Text hilen_read_line();
HILEN_CALL Text hilen_read_input();
HILEN_CALL void hilen_keep_args(int64_t argc, char **argv, int64_t skip);
HILEN_CALL Array hilen_args();
HILEN_CALL Array hilen_stack_trace();
HILEN_CALL Text hilen_command_name();
[[noreturn]] HILEN_CALL void hilen_exit(int32_t code);

HILEN_CALL Text hilen_platform();
HILEN_CALL Result_Text hilen_hostname();
HILEN_CALL int64_t hilen_processors();

#endif
