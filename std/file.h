#ifndef MATH_FILE_H
#define MATH_FILE_H

#include <stdint.h>

#include "result.h"
#include "text.h"

uint8_t math_file_exists(const Text *path);
uint8_t math_folder_exists(const Text *path);
Result_Text math_read_file(const Text *path);
Result math_write_file(const Text *path, const Text *text);
Result math_append_file(const Text *path, const Text *text);
Result math_remove_file(const Text *path);
Result math_copy_file(const Text *from, const Text *to);
Result math_rename(const Text *from, const Text *to);
Result math_make_folder(const Text *path);
Result math_remove_folder(const Text *path);
Result_Text_list math_read_folder(const Text *path);

#endif
