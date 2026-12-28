#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

#include "file.h"
#include "memory.h"

static const char *const NO_FILES = "a browser has no files";

__attribute__((import_module("hilen_file"), import_name("info")))
double browser_file_info(const char *path, size_t length, bool modified);
__attribute__((import_module("hilen_file"), import_name("read")))
int32_t browser_file_read(const char *path, size_t length, double offset, void *out, size_t count);

static int64_t selected_size(TextView path) {
    const char prefix[] = "/selected/";
    if (path.length < sizeof prefix || memcmp(path.bytes, prefix, sizeof prefix - 1)) return -1;
    return (int64_t)browser_file_info(path.bytes, path.length, false);
}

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
    if (selected_size(path) >= 0) {
        return (Result){ .tag = RESULT_ERR, .as.Err = { Text_of_c("selected files are read-only") } };
    }
    return (Result){ .tag = RESULT_ERR, .as.Err = { refusal(verb, path) } };
}

static Result_Text no_text(Text reason) {
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
}

bool hilen_file_exists(TextView path) { return selected_size(path) >= 0; }
bool hilen_folder_exists(TextView path) { return false; }
bool hilen_is_symlink(TextView path) { return false; }

Result_Text hilen_read_file(TextView path) {
    int64_t size = selected_size(path);
    if (size < 0) return no_text(refusal("read", path));
    if (size > INT32_MAX) return no_text(Text_of_c("file too large, use a stream"));
    if (!size) return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_with_length(0) } };
    Text text = Text_try_with_length(size);
    if (!text.bytes) return no_text(Text_of_c("file too large, use a stream"));
    if (browser_file_read(path.bytes, path.length, 0, (char *)text.bytes, size) != size) {
        Text_drop(text);
        return no_text(Text_of_c("cannot read selected file"));
    }
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
}
Result_Text hilen_resolve_path(TextView path) {
    if (selected_size(path) < 0) return no_text(refusal("resolve", path));
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_clone(path) } };
}
Result_Text hilen_read_symlink(TextView path) { return no_text(refusal("read link", path)); }
Result_Text hilen_home() { return no_text(Text_of_c(NO_FILES)); }
Result_Text hilen_current_folder() { return no_text(Text_of_c(NO_FILES)); }

Result_U8_list hilen_read_bytes(TextView path) {
    int64_t size = selected_size(path);
    if (size < 0) return (Result_U8_list){ .tag = RESULT_ERR, .as.Err = { refusal("read", path) } };
    if (size > INT32_MAX) return (Result_U8_list){ .tag = RESULT_ERR, .as.Err = { Text_of_c("file too large, use a stream") } };
    Array bytes = {.data = size ? malloc(size) : nullptr, .count = size, .capacity = size};
    if (size && !bytes.data) return (Result_U8_list){ .tag = RESULT_ERR, .as.Err = { Text_of_c("file too large, use a stream") } };
    if (size && browser_file_read(path.bytes, path.length, 0, bytes.data, size) != size) {
        free(bytes.data);
        return (Result_U8_list){ .tag = RESULT_ERR, .as.Err = { Text_of_c("cannot read selected file") } };
    }
    if (size) hilen_live++;
    return (Result_U8_list){ .tag = RESULT_OK, .as.Ok = { bytes } };
}

Result_Text_list hilen_read_folder(TextView path) {
    return (Result_Text_list){ .tag = RESULT_ERR, .as.Err = { refusal("read", path) } };
}

Result_FileInfo hilen_file_info(TextView path) {
    int64_t size = selected_size(path);
    if (size >= 0) {
        FileInfo info = { .size = size, .is_file = true, .permissions = 0400,
            .modified = { .stamp = (int64_t)browser_file_info(path.bytes, path.length, true) } };
        return (Result_FileInfo){ .tag = RESULT_OK, .as.Ok = { info } };
    }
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

typedef struct HilenFile {
    _Atomic int refs;
    pthread_mutex_t lock;
    int64_t at, size;
    Text path;
    bool closed;
} HilenFile;

static thread_local const char *problem = NULL;
const char *hl_file_problem(void) { return problem ? problem : NO_FILES; }
HilenFile *hl_file_open(const char *path, const char *mode) {
    TextView name = {path, strlen(path)};
    int64_t size = selected_size(name);
    if (size < 0 || strcmp(mode, "rb")) {
        problem = size < 0 ? NO_FILES : "selected files are read-only";
        return nullptr;
    }
    HilenFile *file = calloc(1, sizeof *file);
    if (!file || pthread_mutex_init(&file->lock, nullptr)) {
        free(file);
        problem = "cannot open selected file";
        return nullptr;
    }
    file->refs = 1;
    file->size = size;
    file->path = Text_clone(name);
    return file;
}
void hl_file_retain(HilenFile *file) { atomic_fetch_add(&file->refs, 1); }
void hl_file_drop(HilenFile *file) {
    if (atomic_fetch_sub(&file->refs, 1) != 1) return;
    pthread_mutex_destroy(&file->lock);
    Text_drop(file->path);
    free(file);
}
int32_t hl_file_close(HilenFile *file) {
    pthread_mutex_lock(&file->lock);
    file->closed = true;
    pthread_mutex_unlock(&file->lock);
    return 0;
}
int64_t hl_file_read(HilenFile *file, uint8_t *data, size_t count) {
    pthread_mutex_lock(&file->lock);
    int64_t n = -1;
    TextView path = file->path.view;
    if (!file->closed) n = browser_file_read(path.bytes, path.length, file->at, data, count);
    if (n >= 0) file->at += n;
    else problem = "cannot read selected file";
    pthread_mutex_unlock(&file->lock);
    return n;
}
int32_t hl_file_write(HilenFile *file, const uint8_t *data, size_t count) {
    problem = "selected files are read-only";
    return -1;
}
int64_t hl_file_seek(HilenFile *file, int64_t offset, int32_t origin) {
    pthread_mutex_lock(&file->lock);
    int64_t base = origin == 0 ? 0 : origin == 1 ? file->at : file->size;
    int64_t at = -1;
    if (!file->closed && origin >= 0 && origin <= 2 && offset >= -base && offset <= file->size - base) {
        at = file->at = base + offset;
    } else problem = "invalid selected file position";
    pthread_mutex_unlock(&file->lock);
    return at;
}
int32_t hl_file_flush(HilenFile *file) {
    problem = "selected files are read-only";
    return -1;
}
int32_t hl_file_lock(HilenFile *file, int32_t release, int32_t wait) {
    problem = "cannot lock a browser file";
    return -1;
}
int32_t hl_file_permissions(const char *path, int64_t mode) {
    problem = "cannot change browser file permissions";
    return -1;
}
const char *hl_temp_path(int32_t folder) {
    problem = NO_FILES;
    return "";
}

HilenFolder *hl_folder_open(const char *path) { problem = NO_FILES; return NULL; }
void hl_folder_retain(HilenFolder *folder) {}
void hl_folder_drop(HilenFolder *folder) {}
const char *hl_folder_next(HilenFolder *folder) { return ""; }
bool hl_folder_failed(void) { return true; }
HilenEntry *hl_entry_info(const char *path) { problem = NO_FILES; return NULL; }
void hl_entry_free(HilenEntry *entry) {}

const char *hl_program_path(void) { problem = NO_FILES; return ""; }
bool hl_can_replace(const char *path) { return false; }
bool hl_replace_file(const char *path, const uint8_t *data, size_t count) { problem = NO_FILES; return false; }

bool hl_remove_checked(const char *path, uint64_t device, uint64_t inode, int64_t stamp, bool folder) {
    problem = NO_FILES;
    return false;
}

HilenWatch *hl_watch_open(const char *folder, const char *name) {
    (void)folder;
    (void)name;
    return nullptr;
}

void hl_watch_retain(HilenWatch *watch) { (void)watch; }
void hl_watch_drop(HilenWatch *watch) { (void)watch; }
const char *hl_watch_next(HilenWatch *watch) { (void)watch; return ""; }
