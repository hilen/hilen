#ifndef HILEN_SYSTEM_H
#define HILEN_SYSTEM_H

#include <stdint.h>

#include "result.h"
#include "text.h"

[[noreturn]] void hilen_fail(const char *message);
[[noreturn]] void hilen_fail_text(TextView text);
void hilen_refuse_null(const void *address, const char *function);
Text hilen_env(TextView name);
Text hilen_read_line();
Text hilen_read_input();
void hilen_keep_args(int64_t argc, char **argv, int64_t skip);
Array hilen_args();
Array hilen_stack_trace();
Text hilen_command_name();
[[noreturn]] void hilen_exit(uint8_t code);

Text hilen_platform();
Result_Text hilen_hostname();
int64_t hilen_processors();

#endif
