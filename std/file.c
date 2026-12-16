#define _DEFAULT_SOURCE
#define _POSIX_C_SOURCE 200809L
#define _DARWIN_C_SOURCE

#include <dirent.h>
#include <errno.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

#include "file.h"
#include "memory.h"

static Text math_reason(const char *verb, TextView path, const TextView *to,
                        const char *reason) {
    math_bytes message = {nullptr, 0, 0};
    math_add_bytes(&message, "cannot ", 7);
    math_add_bytes(&message, verb, strlen(verb));
    math_add_bytes(&message, " ", 1);
    math_add_bytes(&message, path.bytes, (size_t)path.length);
    if (to != nullptr) {
        math_add_bytes(&message, " to ", 4);
        math_add_bytes(&message, to->bytes, (size_t)to->length);
    }
    math_add_bytes(&message, ": ", 2);
    size_t start = message.length;
    math_add_bytes(&message, reason, strlen(reason));
    if (message.length > start && message.bytes[start] >= 'A' && message.bytes[start] <= 'Z') {
        message.bytes[start] = (char)(message.bytes[start] - 'A' + 'a');
    }
    Text told = Text_new(message.bytes, (int64_t)message.length);
    free(message.bytes);
    return told;
}

static Text math_reason_of(const char *verb, TextView path, const TextView *to, int error) {
    return math_reason(verb, path, to, strerror(error));
}

static Result math_done(Text reason) {
    if (reason.view.bytes == nullptr) {
        return (Result){ .tag = RESULT_OK };
    }
    return (Result){ .tag = RESULT_ERR, .as.Err = { reason } };
}

static int math_path_fits(TextView path) {
    return memchr(path.bytes, 0, (size_t)path.length) == nullptr;
}

static const char *const MATH_ZERO = "the path holds a 0 byte";

static mode_t math_kind(TextView path) {
    if (!math_path_fits(path)) {
        return 0;
    }
    struct stat info = {};
    Text held = {};
    int found = stat(math_terminated(path, &held), &info) == 0;
    Text_drop(held);
    return found ? info.st_mode : 0;
}

bool math_file_exists(TextView path) {
    return S_ISREG(math_kind(path));
}

bool math_folder_exists(TextView path) {
    return S_ISDIR(math_kind(path));
}

static FILE *math_open_read(TextView path, const char *verb, const TextView *to,
                            Text *reason) {
    if (!math_path_fits(path)) {
        *reason = math_reason(verb, path, to, MATH_ZERO);
        return nullptr;
    }
    if (S_ISDIR(math_kind(path))) {
        *reason = math_reason_of(verb, path, to, EISDIR);
        return nullptr;
    }
    Text held = {};
    FILE *file = fopen(math_terminated(path, &held), "rb");
    int error = errno;
    Text_drop(held);
    if (file == nullptr) {
        *reason = math_reason_of(verb, path, to, error);
    }
    return file;
}

static int math_read_all(FILE *file, math_bytes *into) {
    char chunk[65536] = {};
    size_t got = 0;
    while ((got = fread(chunk, 1, sizeof chunk, file)) > 0) {
        math_add_bytes(into, chunk, got);
    }
    return !ferror(file);
}

Result_Text math_read_file(TextView path) {
    Text reason = {0};
    FILE *file = math_open_read(path, "read", nullptr, &reason);
    if (file == nullptr) {
        return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    math_bytes content = {nullptr, 0, 0};
    errno = 0;
    int read = math_read_all(file, &content);
    int error = errno != 0 ? errno : EIO;
    fclose(file);
    Result_Text result = {};
    if (read) {
        Text text = Text_new(content.bytes, (int64_t)content.length);
        result = (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
    } else {
        result = (Result_Text){ .tag = RESULT_ERR, .as.Err = { math_reason_of("read", path, nullptr, error) } };
    }
    free(content.bytes);
    return result;
}

static Text math_put(TextView path, const char *bytes, size_t length, const char *mode,
                      const char *verb) {
    if (!math_path_fits(path)) {
        return math_reason(verb, path, nullptr, MATH_ZERO);
    }
    Text held = {};
    FILE *file = fopen(math_terminated(path, &held), mode);
    int opened = errno;
    Text_drop(held);
    if (file == nullptr) {
        return math_reason_of(verb, path, nullptr, opened);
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
    return math_reason_of(verb, path, nullptr, error);
}

Result math_write_file(TextView path, TextView text) {
    return math_done(math_put(path, text.bytes, (size_t)text.length, "wb", "write"));
}

Result math_append_file(TextView path, TextView text) {
    return math_done(math_put(path, text.bytes, (size_t)text.length, "ab", "append to"));
}

Result math_remove_file(TextView path) {
    if (!math_path_fits(path)) {
        return math_done(math_reason("remove", path, nullptr, MATH_ZERO));
    }
    if (!math_is_symlink(path) && S_ISDIR(math_kind(path))) {
        return math_done(math_reason_of("remove", path, nullptr, EISDIR));
    }
    Text held = {};
    int removed = unlink(math_terminated(path, &held)) == 0;
    int error = errno;
    Text_drop(held);
    if (!removed) {
        return math_done(math_reason_of("remove", path, nullptr, error));
    }
    return math_done((Text){0});
}

Result math_copy_file(TextView from, TextView to) {
    Text reason = {0};
    FILE *file = math_open_read(from, "copy", &to, &reason);
    if (file == nullptr) {
        return math_done(reason);
    }
    math_bytes content = {nullptr, 0, 0};
    errno = 0;
    int read = math_read_all(file, &content);
    int error = errno != 0 ? errno : EIO;
    fclose(file);
    if (!read) {
        reason = math_reason_of("copy", from, &to, error);
    } else if (!math_path_fits(to)) {
        reason = math_reason("copy", from, &to, MATH_ZERO);
    } else {
        reason = math_put(to, content.bytes, content.length, "wb", "write");
    }
    free(content.bytes);
    return math_done(reason);
}

Result math_rename(TextView from, TextView to) {
    if (!math_path_fits(from) || !math_path_fits(to)) {
        return math_done(math_reason("rename", from, &to, MATH_ZERO));
    }
    Text held_from = {};
    Text held_to = {};
    int renamed = rename(math_terminated(from, &held_from), math_terminated(to, &held_to)) == 0;
    int error = errno;
    Text_drop(held_from);
    Text_drop(held_to);
    if (!renamed) {
        return math_done(math_reason_of("rename", from, &to, error));
    }
    return math_done((Text){0});
}

Result math_make_folder(TextView path) {
    if (!math_path_fits(path)) {
        return math_done(math_reason("make", path, nullptr, MATH_ZERO));
    }
    if (path.length == 0) {
        return math_done(math_reason_of("make", path, nullptr, ENOENT));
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
            Text reason = math_reason_of("make", path, nullptr, errno);
            free(copy);
            return math_done(reason);
        }
        *at = end;
        if (end == 0) {
            break;
        }
    }
    free(copy);
    if (!S_ISDIR(math_kind(path))) {
        return math_done(math_reason_of("make", path, nullptr, EEXIST));
    }
    return math_done((Text){0});
}

Result math_remove_folder(TextView path) {
    if (!math_path_fits(path)) {
        return math_done(math_reason("remove", path, nullptr, MATH_ZERO));
    }
    Text held = {};
    int removed = rmdir(math_terminated(path, &held)) == 0;
    int error = errno;
    Text_drop(held);
    if (!removed) {
        return math_done(math_reason_of("remove", path, nullptr, error));
    }
    return math_done((Text){0});
}

static int math_by_name(const void *first, const void *second) {
    return strcmp(*(char *const *)first, *(char *const *)second);
}

Result_Text_list math_read_folder(TextView path) {
    if (!math_path_fits(path)) {
        Text reason = math_reason("read", path, nullptr, MATH_ZERO);
        return (Result_Text_list){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Text held = {};
    DIR *folder = opendir(math_terminated(path, &held));
    int error = errno;
    Text_drop(held);
    if (folder == nullptr) {
        Text reason = math_reason_of("read", path, nullptr, error);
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
                math_stop("out of memory");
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
        qsort(names, count, sizeof *names, math_by_name);
    }
    Array list = math_texts_new();
    for (size_t at = 0; at < count; at++) {
        math_texts_add(&list, names[at], (int64_t)strlen(names[at]));
        free(names[at]);
    }
    free(names);
    return (Result_Text_list){ .tag = RESULT_OK, .as.Ok = { list } };
}

static TextView math_trim_slashes(TextView path) {
    while (path.length > 1 && path.bytes[path.length - 1] == '/') {
        path.length--;
    }
    return path;
}

static int64_t math_name_start(TextView path) {
    int64_t at = path.length;
    while (at > 0 && path.bytes[at - 1] != '/') {
        at--;
    }
    return at;
}

Text math_file_name(TextView path) {
    path = math_trim_slashes(path);
    int64_t start = math_name_start(path);
    return Text_new(path.bytes + start, path.length - start);
}

Text math_parent_folder(TextView path) {
    path.length = math_name_start(math_trim_slashes(path));
    return path.length == 0 ? Text_of_c(".") : Text_clone(math_trim_slashes(path));
}

Text math_extension(TextView path) {
    path = math_trim_slashes(path);
    int64_t start = math_name_start(path);
    for (int64_t at = path.length - 1; at > start; at--) {
        if (path.bytes[at] == '.') {
            return Text_new(path.bytes + at + 1, path.length - at - 1);
        }
    }
    return Text_of_c("");
}

static Result_Text math_path_error(Text reason) {
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
}

static Result_Text math_path_result(char *path) {
    Text text = Text_of_c(path);
    free(path);
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
}

Result_Text math_resolve_path(TextView path) {
    if (!math_path_fits(path)) {
        return math_path_error(math_reason("resolve", path, nullptr, MATH_ZERO));
    }
    Text held = {};
    char *resolved = realpath(math_terminated(path, &held), nullptr);
    int error = errno;
    Text_drop(held);
    if (resolved == nullptr) {
        return math_path_error(math_reason_of("resolve", path, nullptr, error));
    }
    return math_path_result(resolved);
}

Result_Text math_home() {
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
            math_stop("out of memory");
        }
        int error = getpwuid_r(getuid(), &entry, data, size, &found);
        if (error == 0 && found != nullptr) {
            Text folder = Text_of_c(entry.pw_dir);
            free(data);
            return (Result_Text){ .tag = RESULT_OK, .as.Ok = { folder } };
        }
        free(data);
        if (error != ERANGE) {
            return math_path_error(Text_of_c("cannot find the home folder"));
        }
        size *= 2;
    }
}

Result_Text math_current_folder() {
    char *folder = getcwd(nullptr, 0);
    if (folder == nullptr) {
        return math_path_error(Text_of_c(strerror(errno)));
    }
    return math_path_result(folder);
}

Result math_change_folder(TextView path) {
    if (!math_path_fits(path)) {
        return math_done(math_reason("enter", path, nullptr, MATH_ZERO));
    }
    Text held = {};
    int status = chdir(math_terminated(path, &held));
    int error = errno;
    Text_drop(held);
    return math_done(status == 0 ? (Text){} : math_reason_of("enter", path, nullptr, error));
}

Result_FileInfo math_file_info(TextView path) {
    if (!math_path_fits(path)) {
        Text reason = math_reason("inspect", path, nullptr, MATH_ZERO);
        return (Result_FileInfo){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Text held = {};
    struct stat info = {};
    int status = stat(math_terminated(path, &held), &info);
    int error = errno;
    Text_drop(held);
    if (status != 0) {
        Text reason = math_reason_of("inspect", path, nullptr, error);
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

bool math_is_symlink(TextView path) {
    if (!math_path_fits(path)) {
        return false;
    }
    Text held = {};
    struct stat info = {};
    bool link = lstat(math_terminated(path, &held), &info) == 0 && S_ISLNK(info.st_mode);
    Text_drop(held);
    return link;
}

Result math_make_symlink(TextView target, TextView path) {
    if (!math_path_fits(target) || !math_path_fits(path)) {
        return math_done(math_reason("link", path, &target, MATH_ZERO));
    }
    Text first = {};
    Text second = {};
    int status = symlink(math_terminated(target, &first), math_terminated(path, &second));
    int error = errno;
    Text_drop(first);
    Text_drop(second);
    return math_done(status == 0 ? (Text){} : math_reason_of("link", path, &target, error));
}

Result_Text math_read_symlink(TextView path) {
    if (!math_path_fits(path)) {
        return math_path_error(math_reason("read link", path, nullptr, MATH_ZERO));
    }
    Text held = {};
    const char *name = math_terminated(path, &held);
    size_t size = 128;
    for (;;) {
        char *data = malloc(size);
        if (data == nullptr) {
            math_stop("out of memory");
        }
        ssize_t got = readlink(name, data, size);
        int error = errno;
        if (got < 0 || (size_t)got < size) {
            Text_drop(held);
            if (got < 0) {
                free(data);
                return math_path_error(math_reason_of("read link", path, nullptr, error));
            }
            data[got] = 0;
            return math_path_result(data);
        }
        free(data);
        size *= 2;
    }
}
