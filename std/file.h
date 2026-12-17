#ifndef HILEN_FILE_H
#define HILEN_FILE_H

#include <stdint.h>
#include <stdio.h>
#include <pthread.h>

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

bool hilen_file_exists(TextView path);
bool hilen_folder_exists(TextView path);
Result_Text hilen_read_file(TextView path);
Result_U8_list hilen_read_bytes(TextView path);
Result hilen_write_bytes(TextView path, const Array *bytes);
Result hilen_append_bytes(TextView path, const Array *bytes);
Result hilen_write_file(TextView path, TextView text);
Result hilen_append_file(TextView path, TextView text);
Result hilen_remove_file(TextView path);
Result hilen_copy_file(TextView from, TextView to);
Result hilen_rename(TextView from, TextView to);
Result hilen_make_folder(TextView path);
Result hilen_remove_folder(TextView path);
Result_Text_list hilen_read_folder(TextView path);

Text hilen_file_name(TextView path);
Text hilen_parent_folder(TextView path);
Text hilen_extension(TextView path);
Result_Text hilen_resolve_path(TextView path);
Result_Text hilen_home();
Result_Text hilen_current_folder();
Result hilen_change_folder(TextView path);
Result_FileInfo hilen_file_info(TextView path);
bool hilen_is_symlink(TextView path);
Result hilen_make_symlink(TextView target, TextView path);
Result_Text hilen_read_symlink(TextView path);

typedef struct HilenFile {
    _Atomic int refs;
    pthread_mutex_t lock;
    FILE *stream;
} HilenFile;
HilenFile *hl_file_open(const char *path, const char *mode);
void hl_file_retain(HilenFile *file);
void hl_file_drop(HilenFile *file);
int32_t hl_file_close(HilenFile *file);
int64_t hl_file_read(HilenFile *file, uint8_t *data, size_t count);
int32_t hl_file_write(HilenFile *file, const uint8_t *data, size_t count);
int64_t hl_file_seek(HilenFile *file, int64_t offset, int32_t origin);
int32_t hl_file_flush(HilenFile *file);
const char *hl_file_problem(void);
int32_t hl_file_lock(HilenFile *file, bool release, bool wait);
bool hl_file_matches(const char *pattern, const char *path);
int32_t hl_file_permissions(const char *path, int64_t mode);
const char *hl_temp_path(bool folder);
#endif
