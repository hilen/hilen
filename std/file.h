#ifndef HILEN_FILE_H
#define HILEN_FILE_H

#include "abi.h"
#include <stddef.h>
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

HILEN_CALL bool hilen_file_exists(TextView path);
HILEN_CALL bool hilen_folder_exists(TextView path);
HILEN_CALL Result_Text hilen_read_file(TextView path);
HILEN_CALL Result_U8_list hilen_read_bytes(TextView path);
HILEN_CALL Result hilen_write_bytes(TextView path, const Array *bytes);
HILEN_CALL Result hilen_append_bytes(TextView path, const Array *bytes);
HILEN_CALL Result hilen_write_file(TextView path, TextView text);
HILEN_CALL Result hilen_append_file(TextView path, TextView text);
HILEN_CALL Result hilen_remove_file(TextView path);
HILEN_CALL Result hilen_copy_file(TextView from, TextView to);
HILEN_CALL Result hilen_rename(TextView from, TextView to);
HILEN_CALL Result hilen_make_folder(TextView path);
HILEN_CALL Result hilen_remove_folder(TextView path);
HILEN_CALL Result_Text_list hilen_read_folder(TextView path);

HILEN_CALL Text hilen_file_name(TextView path);
HILEN_CALL Text hilen_parent_folder(TextView path);
HILEN_CALL Text hilen_extension(TextView path);
HILEN_CALL Result_Text hilen_resolve_path(TextView path);
HILEN_CALL Result_Text hilen_home();
HILEN_CALL Result_Text hilen_current_folder();
HILEN_CALL Result hilen_change_folder(TextView path);
HILEN_CALL Result_FileInfo hilen_file_info(TextView path);
HILEN_CALL bool hilen_is_symlink(TextView path);
HILEN_CALL Result hilen_make_symlink(TextView target, TextView path);
HILEN_CALL Result_Text hilen_read_symlink(TextView path);

typedef struct HilenFile HilenFile;
typedef struct HilenFolder HilenFolder;
typedef struct HilenEntry {
    int64_t modified_ns;
    int64_t size, allocated;
    uint64_t device, inode, links;
    bool folder, link;
} HilenEntry;
HILEN_CALL HilenFolder *hl_folder_open(const char *path);
HILEN_CALL void hl_folder_retain(HilenFolder *folder);
HILEN_CALL void hl_folder_drop(HilenFolder *folder);
HILEN_CALL const char *hl_folder_next(HilenFolder *folder);
HILEN_CALL bool hl_folder_failed(void);
HILEN_CALL HilenEntry *hl_entry_info(const char *path);
HILEN_CALL void hl_entry_free(HilenEntry *entry);
static inline int64_t hl_entry_size(HilenEntry *e) { return e->size; }
static inline int64_t hl_entry_allocated(HilenEntry *e) { return e->allocated; }
static inline uint64_t hl_entry_device(HilenEntry *e) { return e->device; }
static inline uint64_t hl_entry_inode(HilenEntry *e) { return e->inode; }
static inline uint64_t hl_entry_links(HilenEntry *e) { return e->links; }
static inline bool hl_entry_folder(HilenEntry *e) { return e->folder; }
static inline bool hl_entry_link(HilenEntry *e) { return e->link; }
static inline int64_t hl_entry_modified_ns(HilenEntry *e) { return e->modified_ns; }
HILEN_CALL bool hl_remove_checked(const char *path, uint64_t device, uint64_t inode, int64_t modified_ns, bool folder);
HILEN_CALL HilenFile *hl_file_open(const char *path, const char *mode);
HILEN_CALL void hl_file_retain(HilenFile *file);
HILEN_CALL void hl_file_drop(HilenFile *file);
HILEN_CALL int32_t hl_file_close(HilenFile *file);
HILEN_CALL int64_t hl_file_read(HilenFile *file, uint8_t *data, size_t count);
HILEN_CALL int32_t hl_file_write(HilenFile *file, const uint8_t *data, size_t count);
HILEN_CALL int64_t hl_file_seek(HilenFile *file, int64_t offset, int32_t origin);
HILEN_CALL int32_t hl_file_flush(HilenFile *file);
HILEN_CALL const char *hl_file_problem(void);
HILEN_CALL const char *hl_program_path(void);
HILEN_CALL bool hl_can_replace(const char *path);
HILEN_CALL bool hl_replace_file(const char *path, const uint8_t *data, size_t count);
HILEN_CALL int32_t hl_file_lock(HilenFile *file, int32_t release, int32_t wait);
HILEN_CALL bool hl_file_matches(const char *pattern, const char *path);
HILEN_CALL int32_t hl_file_permissions(const char *path, int64_t mode);
HILEN_CALL const char *hl_temp_path(int32_t folder);

typedef struct HilenWatch HilenWatch;
HILEN_CALL HilenWatch *hl_watch_open(const char *folder, const char *name);
HILEN_CALL void hl_watch_retain(HilenWatch *watch);
HILEN_CALL void hl_watch_drop(HilenWatch *watch);
HILEN_CALL const char *hl_watch_next(HilenWatch *watch);
#endif
