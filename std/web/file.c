#include <string.h>

#include "file.h"

static const char *const NO_FILES = "a browser has no files";

static Text refusal(const char *verb, TextView path) {
    Text reason = Text_of_c("cannot ");
    Text_add_assign_bytes(&reason, verb, (int64_t)strlen(verb));
    Text_add_assign_bytes(&reason, " ", 1);
    Text_add_assign(&reason, path);
    Text_add_assign_bytes(&reason, ": ", 2);
    Text_add_assign_bytes(&reason, NO_FILES, (int64_t)strlen(NO_FILES));
    return reason;
}

static Result refused(const char *verb, TextView path) {
    return (Result){ .tag = RESULT_ERR, .as.Err = { refusal(verb, path) } };
}

static Result_Text no_text(Text reason) {
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
}

bool hilen_file_exists(TextView path) { return false; }
bool hilen_folder_exists(TextView path) { return false; }
bool hilen_is_symlink(TextView path) { return false; }

Result_Text hilen_read_file(TextView path) { return no_text(refusal("read", path)); }
Result_Text hilen_resolve_path(TextView path) { return no_text(refusal("resolve", path)); }
Result_Text hilen_read_symlink(TextView path) { return no_text(refusal("read link", path)); }
Result_Text hilen_home() { return no_text(Text_of_c(NO_FILES)); }
Result_Text hilen_current_folder() { return no_text(Text_of_c(NO_FILES)); }

Result_U8_list hilen_read_bytes(TextView path) {
    return (Result_U8_list){ .tag = RESULT_ERR, .as.Err = { refusal("read", path) } };
}

Result_Text_list hilen_read_folder(TextView path) {
    return (Result_Text_list){ .tag = RESULT_ERR, .as.Err = { refusal("read", path) } };
}

Result_FileInfo hilen_file_info(TextView path) {
    return (Result_FileInfo){ .tag = RESULT_ERR, .as.Err = { refusal("inspect", path) } };
}

Result hilen_write_file(TextView path, TextView text) { return refused("write", path); }
Result hilen_write_bytes(TextView path, const Array *bytes) { return refused("write", path); }
Result hilen_append_file(TextView path, TextView text) { return refused("append to", path); }
Result hilen_append_bytes(TextView path, const Array *bytes) { return refused("append to", path); }
Result hilen_remove_file(TextView path) { return refused("remove", path); }
Result hilen_copy_file(TextView from, TextView to) { return refused("copy", from); }
Result hilen_rename(TextView from, TextView to) { return refused("rename", from); }
Result hilen_make_folder(TextView path) { return refused("make", path); }
Result hilen_remove_folder(TextView path) { return refused("remove", path); }
Result hilen_change_folder(TextView path) { return refused("enter", path); }
Result hilen_make_symlink(TextView target, TextView path) { return refused("link", path); }

// No file ever opens, so nothing can call the functions that take one.
const char *hl_file_problem(void) { return NO_FILES; }
HilenFile *hl_file_open(const char *path, const char *mode) { return nullptr; }
void hl_file_retain(HilenFile *file) {}
void hl_file_drop(HilenFile *file) {}
int32_t hl_file_close(HilenFile *file) { return -1; }
int64_t hl_file_read(HilenFile *file, uint8_t *data, size_t count) { return -1; }
int32_t hl_file_write(HilenFile *file, const uint8_t *data, size_t count) { return -1; }
int64_t hl_file_seek(HilenFile *file, int64_t offset, int32_t origin) { return -1; }
int32_t hl_file_flush(HilenFile *file) { return -1; }
int32_t hl_file_lock(HilenFile *file, int32_t release, int32_t wait) { return -1; }
int32_t hl_file_permissions(const char *path, int64_t mode) { return -1; }
const char *hl_temp_path(int32_t folder) { return ""; }
