#ifndef MATH_FILE_H
#define MATH_FILE_H

#include <stdint.h>

#include "result.h"
#include "text.h"
#include "time.h"

typedef struct FileInfo {
    int64_t size;
    Time modified;
    bool is_file;
    bool is_folder;
    int64_t permissions;
} FileInfo;

typedef struct Result_FileInfo {
    Result_Case tag;
    union {
        struct { FileInfo value_0; } Ok;
        struct { Text value_0; } Err;
    } as;
} Result_FileInfo;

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

Text math_file_name(TextView path);
Text math_parent_folder(TextView path);
Text math_extension(TextView path);
Result_Text math_resolve_path(TextView path);
Result_Text math_home();
Result_Text math_current_folder();
Result math_change_folder(TextView path);
Result_FileInfo math_file_info(TextView path);
bool math_is_symlink(TextView path);
Result math_make_symlink(TextView target, TextView path);
Result_Text math_read_symlink(TextView path);

#endif
