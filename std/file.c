#define _DEFAULT_SOURCE
#define _POSIX_C_SOURCE 200809L
#define _DARWIN_C_SOURCE

#include <dirent.h>
#include <errno.h>
#include <pwd.h>
#include <stdio.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

#include "file.h"
#include "memory.h"

static Text hilen_reason(const char *verb, TextView path, const TextView *to,
                        const char *reason) {
    hilen_bytes message = {nullptr, 0, 0};
    hilen_add_bytes(&message, "cannot ", 7);
    hilen_add_bytes(&message, verb, strlen(verb));
    hilen_add_bytes(&message, " ", 1);
    hilen_add_bytes(&message, path.bytes, (size_t)path.length);
    if (to != nullptr) {
        hilen_add_bytes(&message, " to ", 4);
        hilen_add_bytes(&message, to->bytes, (size_t)to->length);
    }
    hilen_add_bytes(&message, ": ", 2);
    size_t start = message.length;
    hilen_add_bytes(&message, reason, strlen(reason));
    if (message.length > start && message.bytes[start] >= 'A' && message.bytes[start] <= 'Z') {
        message.bytes[start] = (char)(message.bytes[start] - 'A' + 'a');
    }
    Text told = Text_new(message.bytes, (int64_t)message.length);
    free(message.bytes);
    return told;
}

static Text hilen_reason_of(const char *verb, TextView path, const TextView *to, int error) {
    return hilen_reason(verb, path, to, strerror(error));
}

static Result hilen_done(Text reason) {
    if (reason.view.bytes == nullptr) {
        return (Result){ .tag = RESULT_OK };
    }
    return (Result){ .tag = RESULT_ERR, .as.Err = { reason } };
}

static int hilen_path_fits(TextView path) {
    return memchr(path.bytes, 0, (size_t)path.length) == nullptr;
}

static const char *const HILEN_ZERO = "the path holds a 0 byte";

static mode_t hilen_kind(TextView path) {
    if (!hilen_path_fits(path)) {
        return 0;
    }
    struct stat info = {};
    Text held = {};
    int found = stat(hilen_terminated(path, &held), &info) == 0;
    Text_drop(held);
    return found ? info.st_mode : 0;
}

bool hilen_file_exists(TextView path) {
    return S_ISREG(hilen_kind(path));
}

bool hilen_folder_exists(TextView path) {
    return S_ISDIR(hilen_kind(path));
}

static FILE *hilen_open_read(TextView path, const char *verb, const TextView *to,
                            Text *reason) {
    if (!hilen_path_fits(path)) {
        *reason = hilen_reason(verb, path, to, HILEN_ZERO);
        return nullptr;
    }
    if (S_ISDIR(hilen_kind(path))) {
        *reason = hilen_reason_of(verb, path, to, EISDIR);
        return nullptr;
    }
    Text held = {};
    FILE *file = fopen(hilen_terminated(path, &held), "rb");
    int error = errno;
    Text_drop(held);
    if (file == nullptr) {
        *reason = hilen_reason_of(verb, path, to, error);
    }
    return file;
}

static int hilen_read_all(FILE *file, hilen_bytes *into) {
    char chunk[65536] = {};
    size_t got = 0;
    while ((got = fread(chunk, 1, sizeof chunk, file)) > 0) {
        hilen_add_bytes(into, chunk, got);
    }
    return !ferror(file);
}

static Text hilen_read_content(TextView path, hilen_bytes *content) {
    Text reason = {0};
    FILE *file = hilen_open_read(path, "read", nullptr, &reason);
    if (file == nullptr) {
        return reason;
    }
    errno = 0;
    int read = hilen_read_all(file, content);
    int error = errno != 0 ? errno : EIO;
    fclose(file);
    if (!read) {
        free(content->bytes);
        return hilen_reason_of("read", path, nullptr, error);
    }
    return (Text){0};
}

Result_Text hilen_read_file(TextView path) {
    hilen_bytes content = {};
    Text reason = hilen_read_content(path, &content);
    if (reason.view.bytes != nullptr) {
        return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Text text = Text_new(content.bytes, (int64_t)content.length);
    free(content.bytes);
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
}

Result_U8_list hilen_read_bytes(TextView path) {
    hilen_bytes content = {};
    Text reason = hilen_read_content(path, &content);
    if (reason.view.bytes != nullptr) {
        return (Result_U8_list){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Array bytes = Array_new(0, &(hilen_type){ .size = 1 });
    if (content.capacity > 0) {
        bytes = (Array){(unsigned char *)content.bytes, (int64_t)content.length, (int64_t)content.capacity};
        hilen_live++;
    }
    return (Result_U8_list){ .tag = RESULT_OK, .as.Ok = { bytes } };
}

static Text hilen_put(TextView path, const char *bytes, size_t length, const char *mode,
                      const char *verb) {
    if (!hilen_path_fits(path)) {
        return hilen_reason(verb, path, nullptr, HILEN_ZERO);
    }
    Text held = {};
    FILE *file = fopen(hilen_terminated(path, &held), mode);
    int opened = errno;
    Text_drop(held);
    if (file == nullptr) {
        return hilen_reason_of(verb, path, nullptr, opened);
    }
    errno = 0;
    int written = fwrite(bytes, 1, length, file) == length;
    int error = errno != 0 ? errno : EIO;
    int closed = fclose(file) == 0;
    if (written && !closed) {
        error = errno != 0 ? errno : EIO;
    }
    if (written && closed) {
        return (Text){0};
    }
    return hilen_reason_of(verb, path, nullptr, error);
}

Result hilen_write_file(TextView path, TextView text) {
    return hilen_done(hilen_put(path, text.bytes, (size_t)text.length, "wb", "write"));
}

Result hilen_append_file(TextView path, TextView text) {
    return hilen_done(hilen_put(path, text.bytes, (size_t)text.length, "ab", "append to"));
}

Result hilen_write_bytes(TextView path, const Array *bytes) {
    return hilen_done(hilen_put(path, (const char *)bytes->data, (size_t)bytes->count, "wb", "write"));
}

Result hilen_append_bytes(TextView path, const Array *bytes) {
    return hilen_done(hilen_put(path, (const char *)bytes->data, (size_t)bytes->count, "ab", "append to"));
}

Result hilen_remove_file(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_done(hilen_reason("remove", path, nullptr, HILEN_ZERO));
    }
    if (!hilen_is_symlink(path) && S_ISDIR(hilen_kind(path))) {
        return hilen_done(hilen_reason_of("remove", path, nullptr, EISDIR));
    }
    Text held = {};
    int removed = unlink(hilen_terminated(path, &held)) == 0;
    int error = errno;
    Text_drop(held);
    if (!removed) {
        return hilen_done(hilen_reason_of("remove", path, nullptr, error));
    }
    return hilen_done((Text){0});
}

Result hilen_copy_file(TextView from, TextView to) {
    Text reason = {0};
    FILE *file = hilen_open_read(from, "copy", &to, &reason);
    if (file == nullptr) {
        return hilen_done(reason);
    }
    hilen_bytes content = {nullptr, 0, 0};
    errno = 0;
    int read = hilen_read_all(file, &content);
    int error = errno != 0 ? errno : EIO;
    fclose(file);
    if (!read) {
        reason = hilen_reason_of("copy", from, &to, error);
    } else if (!hilen_path_fits(to)) {
        reason = hilen_reason("copy", from, &to, HILEN_ZERO);
    } else {
        reason = hilen_put(to, content.bytes, content.length, "wb", "write");
    }
    free(content.bytes);
    return hilen_done(reason);
}

Result hilen_rename(TextView from, TextView to) {
    if (!hilen_path_fits(from) || !hilen_path_fits(to)) {
        return hilen_done(hilen_reason("rename", from, &to, HILEN_ZERO));
    }
    Text held_from = {};
    Text held_to = {};
    int renamed = rename(hilen_terminated(from, &held_from), hilen_terminated(to, &held_to)) == 0;
    int error = errno;
    Text_drop(held_from);
    Text_drop(held_to);
    if (!renamed) {
        return hilen_done(hilen_reason_of("rename", from, &to, error));
    }
    return hilen_done((Text){0});
}

Result hilen_make_folder(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_done(hilen_reason("make", path, nullptr, HILEN_ZERO));
    }
    if (path.length == 0) {
        return hilen_done(hilen_reason_of("make", path, nullptr, ENOENT));
    }
    char *copy = malloc((size_t)path.length + 1);
    memcpy(copy, path.bytes, (size_t)path.length);
    copy[path.length] = 0;
    for (char *at = copy + 1;; at++) {
        if (*at != '/' && *at != 0) {
            continue;
        }
        char end = *at;
        *at = 0;
        if (mkdir(copy, 0777) != 0 && errno != EEXIST) {
            Text reason = hilen_reason_of("make", path, nullptr, errno);
            free(copy);
            return hilen_done(reason);
        }
        *at = end;
        if (end == 0) {
            break;
        }
    }
    free(copy);
    if (!S_ISDIR(hilen_kind(path))) {
        return hilen_done(hilen_reason_of("make", path, nullptr, EEXIST));
    }
    return hilen_done((Text){0});
}

Result hilen_remove_folder(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_done(hilen_reason("remove", path, nullptr, HILEN_ZERO));
    }
    Text held = {};
    int removed = rmdir(hilen_terminated(path, &held)) == 0;
    int error = errno;
    Text_drop(held);
    if (!removed) {
        return hilen_done(hilen_reason_of("remove", path, nullptr, error));
    }
    return hilen_done((Text){0});
}

static int hilen_by_name(const void *first, const void *second) {
    return strcmp(*(char *const *)first, *(char *const *)second);
}

Result_Text_list hilen_read_folder(TextView path) {
    if (!hilen_path_fits(path)) {
        Text reason = hilen_reason("read", path, nullptr, HILEN_ZERO);
        return (Result_Text_list){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Text held = {};
    DIR *folder = opendir(hilen_terminated(path, &held));
    int error = errno;
    Text_drop(held);
    if (folder == nullptr) {
        Text reason = hilen_reason_of("read", path, nullptr, error);
        return (Result_Text_list){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    char **names = nullptr;
    size_t count = 0;
    size_t capacity = 0;
    struct dirent *entry = nullptr;
    while ((entry = readdir(folder)) != nullptr) {
        if (strcmp(entry->d_name, ".") == 0 || strcmp(entry->d_name, "..") == 0) {
            continue;
        }
        if (count == capacity) {
            capacity = capacity < 16 ? 16 : capacity * 2;
            char **grown = realloc(names, capacity * sizeof *names);
            if (grown == nullptr) {
                hilen_stop("out of memory");
            }
            names = grown;
        }
        size_t length = strlen(entry->d_name);
        names[count] = malloc(length + 1);
        memcpy(names[count], entry->d_name, length + 1);
        count++;
    }
    closedir(folder);
    if (count > 0) {
        qsort(names, count, sizeof *names, hilen_by_name);
    }
    Array list = hilen_texts_new();
    for (size_t at = 0; at < count; at++) {
        hilen_texts_add(&list, names[at], (int64_t)strlen(names[at]));
        free(names[at]);
    }
    free(names);
    return (Result_Text_list){ .tag = RESULT_OK, .as.Ok = { list } };
}

static TextView hilen_trim_slashes(TextView path) {
    while (path.length > 1 && path.bytes[path.length - 1] == '/') {
        path.length--;
    }
    return path;
}

static int64_t hilen_name_start(TextView path) {
    int64_t at = path.length;
    while (at > 0 && path.bytes[at - 1] != '/') {
        at--;
    }
    return at;
}

Text hilen_file_name(TextView path) {
    path = hilen_trim_slashes(path);
    int64_t start = hilen_name_start(path);
    return Text_new(path.bytes + start, path.length - start);
}

Text hilen_parent_folder(TextView path) {
    path.length = hilen_name_start(hilen_trim_slashes(path));
    return path.length == 0 ? Text_of_c(".") : Text_clone(hilen_trim_slashes(path));
}

Text hilen_extension(TextView path) {
    path = hilen_trim_slashes(path);
    int64_t start = hilen_name_start(path);
    for (int64_t at = path.length - 1; at > start; at--) {
        if (path.bytes[at] == '.') {
            return Text_new(path.bytes + at + 1, path.length - at - 1);
        }
    }
    return Text_of_c("");
}

static Result_Text hilen_path_error(Text reason) {
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
}

static Result_Text hilen_path_result(char *path) {
    Text text = Text_of_c(path);
    free(path);
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
}

Result_Text hilen_resolve_path(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_path_error(hilen_reason("resolve", path, nullptr, HILEN_ZERO));
    }
    Text held = {};
    char *resolved = realpath(hilen_terminated(path, &held), nullptr);
    int error = errno;
    Text_drop(held);
    if (resolved == nullptr) {
        return hilen_path_error(hilen_reason_of("resolve", path, nullptr, error));
    }
    return hilen_path_result(resolved);
}

Result_Text hilen_home() {
    const char *home = getenv("HOME");
    if (home != nullptr && home[0] != 0) {
        return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_of_c(home) } };
    }
    struct passwd entry = {};
    struct passwd *found = nullptr;
    size_t size = 1024;
    for (;;) {
        char *data = malloc(size);
        if (data == nullptr) {
            hilen_stop("out of memory");
        }
        int error = getpwuid_r(getuid(), &entry, data, size, &found);
        if (error == 0 && found != nullptr) {
            Text folder = Text_of_c(entry.pw_dir);
            free(data);
            return (Result_Text){ .tag = RESULT_OK, .as.Ok = { folder } };
        }
        free(data);
        if (error != ERANGE) {
            return hilen_path_error(Text_of_c("cannot find the home folder"));
        }
        size *= 2;
    }
}

Result_Text hilen_current_folder() {
    char *folder = getcwd(nullptr, 0);
    if (folder == nullptr) {
        return hilen_path_error(Text_of_c(strerror(errno)));
    }
    return hilen_path_result(folder);
}

Result hilen_change_folder(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_done(hilen_reason("enter", path, nullptr, HILEN_ZERO));
    }
    Text held = {};
    int status = chdir(hilen_terminated(path, &held));
    int error = errno;
    Text_drop(held);
    return hilen_done(status == 0 ? (Text){} : hilen_reason_of("enter", path, nullptr, error));
}

Result_FileInfo hilen_file_info(TextView path) {
    if (!hilen_path_fits(path)) {
        Text reason = hilen_reason("inspect", path, nullptr, HILEN_ZERO);
        return (Result_FileInfo){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Text held = {};
    struct stat info = {};
    int status = stat(hilen_terminated(path, &held), &info);
    int error = errno;
    Text_drop(held);
    if (status != 0) {
        Text reason = hilen_reason_of("inspect", path, nullptr, error);
        return (Result_FileInfo){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
#ifdef __APPLE__
    struct timespec modified = info.st_mtimespec;
#else
    struct timespec modified = info.st_mtim;
#endif
    FileInfo value = {
        .size = info.st_size,
        .modified = { .stamp = modified.tv_sec * 1000 + modified.tv_nsec / 1000000, .zone = 0 },
        .is_file = S_ISREG(info.st_mode),
        .is_folder = S_ISDIR(info.st_mode),
        .permissions = info.st_mode & 07777
    };
    return (Result_FileInfo){ .tag = RESULT_OK, .as.Ok = { value } };
}

bool hilen_is_symlink(TextView path) {
    if (!hilen_path_fits(path)) {
        return false;
    }
    Text held = {};
    struct stat info = {};
    bool link = lstat(hilen_terminated(path, &held), &info) == 0 && S_ISLNK(info.st_mode);
    Text_drop(held);
    return link;
}

Result hilen_make_symlink(TextView target, TextView path) {
    if (!hilen_path_fits(target) || !hilen_path_fits(path)) {
        return hilen_done(hilen_reason("link", path, &target, HILEN_ZERO));
    }
    Text first = {};
    Text second = {};
    int status = symlink(hilen_terminated(target, &first), hilen_terminated(path, &second));
    int error = errno;
    Text_drop(first);
    Text_drop(second);
    return hilen_done(status == 0 ? (Text){} : hilen_reason_of("link", path, &target, error));
}

Result_Text hilen_read_symlink(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_path_error(hilen_reason("read link", path, nullptr, HILEN_ZERO));
    }
    Text held = {};
    const char *name = hilen_terminated(path, &held);
    size_t size = 128;
    for (;;) {
        char *data = malloc(size);
        if (data == nullptr) {
            hilen_stop("out of memory");
        }
        ssize_t got = readlink(name, data, size);
        int error = errno;
        if (got < 0 || (size_t)got < size) {
            Text_drop(held);
            if (got < 0) {
                free(data);
                return hilen_path_error(hilen_reason_of("read link", path, nullptr, error));
            }
            data[got] = 0;
            return hilen_path_result(data);
        }
        free(data);
        size *= 2;
    }
}

static thread_local int file_error = 0;

const char *hl_file_problem(void) {
    return strerror(file_error);
}

HilenFile *hl_file_open(const char *path, const char *mode) {
    FILE *stream = fopen(path, mode);
    if (!stream) { file_error = errno; return NULL; }
    HilenFile *file = calloc(1, sizeof *file);
    if (!file || pthread_mutex_init(&file->lock, NULL)) {
        free(file);
        fclose(stream);
        file_error = ENOMEM;
        return NULL;
    }
    file->refs = 1;
    file->stream = stream;
    return file;
}

void hl_file_retain(HilenFile *file) {
    atomic_fetch_add(&file->refs, 1);
}

int32_t hl_file_close(HilenFile *file) {
    pthread_mutex_lock(&file->lock);
    int status = file->stream ? fclose(file->stream) : 0;
    if (status) file_error = errno;
    file->stream = NULL;
    pthread_mutex_unlock(&file->lock);
    return status;
}

void hl_file_drop(HilenFile *file) {
    if (atomic_fetch_sub(&file->refs, 1) != 1) return;
    hl_file_close(file);
    pthread_mutex_destroy(&file->lock);
    free(file);
}

int64_t hl_file_read(HilenFile *file, uint8_t *data, size_t count) {
    pthread_mutex_lock(&file->lock);
    int64_t n = -1;
    if (!file->stream) file_error = EBADF;
    else {
        n = count ? (int64_t)fread(data, 1, count, file->stream) : 0;
        if (ferror(file->stream)) { file_error = errno; n = -1; }
    }
    pthread_mutex_unlock(&file->lock);
    return n;
}

int32_t hl_file_write(HilenFile *file, const uint8_t *data, size_t count) {
    pthread_mutex_lock(&file->lock);
    int status = -1;
    if (!file->stream) file_error = EBADF;
    else if (!count || fwrite(data, 1, count, file->stream) == count) status = 0;
    else file_error = errno;
    pthread_mutex_unlock(&file->lock);
    return status;
}

int64_t hl_file_seek(HilenFile *file, int64_t offset, int32_t origin) {
    pthread_mutex_lock(&file->lock);
    int64_t pos = -1;
    if (!file->stream) file_error = EBADF;
    else {
        if (!fseeko(file->stream, offset, origin)) pos = ftello(file->stream);
        if (pos < 0) file_error = errno;
    }
    pthread_mutex_unlock(&file->lock);
    return pos;
}

int32_t hl_file_flush(HilenFile *file) {
    pthread_mutex_lock(&file->lock);
    int status = file->stream ? fflush(file->stream) : -1;
    if (status) file_error = file->stream ? errno : EBADF;
    pthread_mutex_unlock(&file->lock);
    return status;
}

#include <fnmatch.h>
#include <sys/file.h>

int32_t hl_file_lock(HilenFile *file, bool release, bool wait) {
    pthread_mutex_lock(&file->lock);
    int flags = release ? LOCK_UN : LOCK_EX | (wait ? 0 : LOCK_NB);
    int status = file->stream ? flock(fileno(file->stream), flags) : -1;
    if (status) file_error = file->stream ? errno : EBADF;
    pthread_mutex_unlock(&file->lock);
    return status;
}

bool hl_file_matches(const char *pattern, const char *path) {
    return fnmatch(pattern, path, FNM_PATHNAME) == 0;
}

int32_t hl_file_permissions(const char *path, int64_t mode) {
    if (mode < 0 || mode > 07777) { file_error = EINVAL; return -1; }
    int status = chmod(path, (mode_t)mode);
    if (status) file_error = errno;
    return status;
}

const char *hl_temp_path(bool folder) {
    static thread_local char path[4096] = {};
    const char *root = getenv("TMPDIR");
    int n = snprintf(path, sizeof path, "%s/hilen-XXXXXX", root && *root ? root : "/tmp");
    if (n < 0 || n >= (int)sizeof path) { file_error = ENAMETOOLONG; return ""; }
    if (folder) {
        if (mkdtemp(path)) return path;
    } else {
        int fd = mkstemp(path);
        if (fd >= 0) { close(fd); return path; }
    }
    file_error = errno;
    return "";
}
