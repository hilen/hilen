#ifndef MATH_FILE_H
#define MATH_FILE_H

#include <stdint.h>

#include "result.h"
#include "text.h"

bool math_file_exists(TextView path);
bool math_folder_exists(TextView path);
Result_Text math_read_file(TextView path);
Result math_write_file(TextView path, TextView text);
Result math_append_file(TextView path, TextView text);
Result math_remove_file(TextView path);
Result math_copy_file(TextView from, TextView to);
Result math_rename(TextView from, TextView to);
Result math_make_folder(TextView path);
Result math_remove_folder(TextView path);
Result_Text_list math_read_folder(TextView path);

#endif
