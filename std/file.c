#define _DEFAULT_SOURCE
#define _POSIX_C_SOURCE 200809L
#define _DARWIN_C_SOURCE

#include <dirent.h>
#include <errno.h>
#include <limits.h>
#include <pthread.h>
#ifdef _WIN32
#include <windows.h>
#include <winioctl.h>
#include <ntdef.h>
#include <wchar.h>
#include <direct.h>
#include <io.h>
#else
#include <pwd.h>
#include <fcntl.h>
#endif
#include <stdio.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

#ifdef __APPLE__
#include <TargetConditionals.h>
#if TARGET_OS_OSX
#define FileInfo AppleFinderFileInfo
#include <CoreServices/CoreServices.h>
#undef FileInfo
#include <dispatch/dispatch.h>
__asm__(".linker_option \"-framework\", \"CoreServices\"");
__asm__(".linker_option \"-framework\", \"CoreFoundation\"");
#endif
#endif

#include "file.h"
#include "memory.h"

typedef struct HilenFile {
    _Atomic int refs;
    pthread_mutex_t lock;
    FILE *stream;
} HilenFile;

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

#ifdef _WIN32
static wchar_t *windows_path(TextView path) {
    if (path.length <= 0 || path.length > INT_MAX || !hilen_path_fits(path)) return NULL;
    int count = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path.bytes, (int)path.length, NULL, 0);
    if (!count) return NULL;
    wchar_t *name = calloc(count + 1, sizeof *name);
    if (!name) hilen_stop("out of memory");
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path.bytes, (int)path.length, name, count);
    for (int i = 0; i < count; i++) if (name[i] == '/') name[i] = L'\\';
    return name;
}
#endif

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

HILEN_CALL bool hilen_file_exists(TextView path) {
    return S_ISREG(hilen_kind(path));
}

HILEN_CALL bool hilen_folder_exists(TextView path) {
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

HILEN_CALL Result_Text hilen_read_file(TextView path) {
    hilen_bytes content = {};
    Text reason = hilen_read_content(path, &content);
    if (reason.view.bytes != nullptr) {
        return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Text text = Text_new(content.bytes, (int64_t)content.length);
    free(content.bytes);
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
}

HILEN_CALL Result_U8_list hilen_read_bytes(TextView path) {
    hilen_bytes content = {};
    Text reason = hilen_read_content(path, &content);
    if (reason.view.bytes != nullptr) {
        return (Result_U8_list){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    Array bytes = Array_new(0, &(hilen_type){ .size = 1 });
    if (content.capacity > 0) {
        bytes = (Array){.data = content.bytes, .count = content.length, .capacity = content.capacity};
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

HILEN_CALL Result hilen_write_file(TextView path, TextView text) {
    return hilen_done(hilen_put(path, text.bytes, (size_t)text.length, "wb", "write"));
}

HILEN_CALL Result hilen_append_file(TextView path, TextView text) {
    return hilen_done(hilen_put(path, text.bytes, (size_t)text.length, "ab", "append to"));
}

HILEN_CALL Result hilen_write_bytes(TextView path, const Array *bytes) {
    return hilen_done(hilen_put(path, (const char *)bytes->data, (size_t)bytes->count, "wb", "write"));
}

HILEN_CALL Result hilen_append_bytes(TextView path, const Array *bytes) {
    return hilen_done(hilen_put(path, (const char *)bytes->data, (size_t)bytes->count, "ab", "append to"));
}

HILEN_CALL Result hilen_remove_file(TextView path) {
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

HILEN_CALL Result hilen_copy_file(TextView from, TextView to) {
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

HILEN_CALL Result hilen_rename(TextView from, TextView to) {
    if (!hilen_path_fits(from) || !hilen_path_fits(to)) {
        return hilen_done(hilen_reason("rename", from, &to, HILEN_ZERO));
    }
    Text held_from = {};
    Text held_to = {};
#ifdef _WIN32
    int renamed = MoveFileExA(hilen_terminated(from, &held_from), hilen_terminated(to, &held_to), MOVEFILE_REPLACE_EXISTING);
    if (!renamed) errno = GetLastError() == ERROR_FILE_NOT_FOUND ? ENOENT : EACCES;
#else
    int renamed = rename(hilen_terminated(from, &held_from), hilen_terminated(to, &held_to)) == 0;
#endif
    int error = errno;
    Text_drop(held_from);
    Text_drop(held_to);
    if (!renamed) {
        return hilen_done(hilen_reason_of("rename", from, &to, error));
    }
    return hilen_done((Text){0});
}

HILEN_CALL Result hilen_make_folder(TextView path) {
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
#ifdef _WIN32
        int status = _mkdir(copy);
#else
        int status = mkdir(copy, 0777);
#endif
        if (status != 0 && errno != EEXIST) {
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

HILEN_CALL Result hilen_remove_folder(TextView path) {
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

HILEN_CALL Result_Text_list hilen_read_folder(TextView path) {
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

static Result_Text hilen_path_error(Text reason) {
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { reason } };
}

static Result_Text hilen_path_result(char *path) {
    Text text = Text_of_c(path);
    free(path);
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
}

HILEN_CALL Result_Text hilen_resolve_path(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_path_error(hilen_reason("resolve", path, nullptr, HILEN_ZERO));
    }
    Text held = {};
#ifdef _WIN32
    char *resolved = _fullpath(NULL, hilen_terminated(path, &held), 0);
    if (resolved) for (char *p = resolved; *p; p++) if (*p == '\\') *p = '/';
#else
    char *resolved = realpath(hilen_terminated(path, &held), nullptr);
#endif
    int error = errno;
    Text_drop(held);
    if (resolved == nullptr) {
        return hilen_path_error(hilen_reason_of("resolve", path, nullptr, error));
    }
    return hilen_path_result(resolved);
}

HILEN_CALL Result_Text hilen_home() {
    const char *home = getenv("HOME");
    if (home != nullptr && home[0] != 0) {
        return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_of_c(home) } };
    }
#ifdef _WIN32
    home = getenv("USERPROFILE");
    return home ? (Result_Text){.tag = RESULT_OK, .as.Ok = {Text_of_c(home)}} :
                  hilen_path_error(Text_of_c("cannot find the home folder"));
#else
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
#endif
}

HILEN_CALL Result_Text hilen_current_folder() {
    char *folder = getcwd(nullptr, 0);
    if (folder == nullptr) {
        return hilen_path_error(Text_of_c(strerror(errno)));
    }
    return hilen_path_result(folder);
}

HILEN_CALL Result hilen_change_folder(TextView path) {
    if (!hilen_path_fits(path)) {
        return hilen_done(hilen_reason("enter", path, nullptr, HILEN_ZERO));
    }
    Text held = {};
    int status = chdir(hilen_terminated(path, &held));
    int error = errno;
    Text_drop(held);
    return hilen_done(status == 0 ? (Text){} : hilen_reason_of("enter", path, nullptr, error));
}

HILEN_CALL Result_FileInfo hilen_file_info(TextView path) {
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
#ifdef _WIN32
    struct timespec modified = {.tv_sec = info.st_mtime};
#elif defined(__APPLE__)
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

HILEN_CALL bool hilen_is_symlink(TextView path) {
    if (!hilen_path_fits(path)) {
        return false;
    }
    Text held = {};
    struct stat info = {};
#ifdef _WIN32
    wchar_t *name = windows_path(path);
    DWORD attributes = name ? GetFileAttributesW(name) : INVALID_FILE_ATTRIBUTES;
    free(name);
    bool link = attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_REPARSE_POINT);
#else
    bool link = lstat(hilen_terminated(path, &held), &info) == 0 && S_ISLNK(info.st_mode);
#endif
    Text_drop(held);
    return link;
}

HILEN_CALL Result hilen_make_symlink(TextView target, TextView path) {
    if (!hilen_path_fits(target) || !hilen_path_fits(path)) {
        return hilen_done(hilen_reason("link", path, &target, HILEN_ZERO));
    }
    Text first = {};
    Text second = {};
#ifdef _WIN32
    DWORD flags = SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE;
    wchar_t *name = windows_path(path);
    wchar_t *to = windows_path(target);
    if (!name || !to) {
        free(name);
        free(to);
        return hilen_done(hilen_reason_of("link", path, &target, EINVAL));
    }
    wchar_t *relative = NULL;
    wchar_t *slash = wcsrchr(name, L'\\');
    if (slash && to[0] != L'\\' && to[1] != L':') {
        size_t prefix = slash - name + 1;
        relative = calloc(prefix + wcslen(to) + 1, sizeof *relative);
        if (!relative) hilen_stop("out of memory");
        wmemcpy(relative, name, prefix);
        wcscpy(relative + prefix, to);
    }
    DWORD attributes = GetFileAttributesW(relative ? relative : to);
    if (attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY))
        flags |= SYMBOLIC_LINK_FLAG_DIRECTORY;
    int status = !CreateSymbolicLinkW(name, to, flags);
    DWORD code = GetLastError();
    free(relative);
    free(to);
    free(name);
    if (status && code == ERROR_PRIVILEGE_NOT_HELD)
        return hilen_done(hilen_reason("link", path, &target, "Windows requires permission to create symbolic links"));
    if (status) errno = code == ERROR_ALREADY_EXISTS ? EEXIST : EACCES;
#else
    int status = symlink(hilen_terminated(target, &first), hilen_terminated(path, &second));
#endif
    int error = errno;
    Text_drop(first);
    Text_drop(second);
    return hilen_done(status == 0 ? (Text){} : hilen_reason_of("link", path, &target, error));
}

HILEN_CALL Result_Text hilen_read_symlink(TextView path) {
#ifdef _WIN32
    wchar_t *name = windows_path(path);
    if (!name) return hilen_path_error(Text_of_c("invalid link path"));
    HANDLE file = CreateFileW(name, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                              NULL, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS, NULL);
    free(name);
    if (file == INVALID_HANDLE_VALUE) return hilen_path_error(hilen_reason("read link", path, NULL, "cannot open link"));
    alignas(REPARSE_DATA_BUFFER) unsigned char storage[MAXIMUM_REPARSE_DATA_BUFFER_SIZE] = {};
    REPARSE_DATA_BUFFER *buffer = (REPARSE_DATA_BUFFER *)storage;
    DWORD size = 0;
    BOOL ok = DeviceIoControl(file, FSCTL_GET_REPARSE_POINT, NULL, 0, storage, sizeof storage, &size, NULL);
    CloseHandle(file);
    if (!ok || size < 8) return hilen_path_error(Text_of_c("not a symbolic link"));
    DWORD base, offset, length;
    if (buffer->ReparseTag == IO_REPARSE_TAG_SYMLINK && size >= 20) {
        base = offsetof(REPARSE_DATA_BUFFER, SymbolicLinkReparseBuffer.PathBuffer);
        offset = buffer->SymbolicLinkReparseBuffer.PrintNameOffset;
        length = buffer->SymbolicLinkReparseBuffer.PrintNameLength;
        if (!length) {
            offset = buffer->SymbolicLinkReparseBuffer.SubstituteNameOffset;
            length = buffer->SymbolicLinkReparseBuffer.SubstituteNameLength;
        }
    } else if (buffer->ReparseTag == IO_REPARSE_TAG_MOUNT_POINT && size >= 16) {
        base = offsetof(REPARSE_DATA_BUFFER, MountPointReparseBuffer.PathBuffer);
        offset = buffer->MountPointReparseBuffer.PrintNameOffset;
        length = buffer->MountPointReparseBuffer.PrintNameLength;
        if (!length) {
            offset = buffer->MountPointReparseBuffer.SubstituteNameOffset;
            length = buffer->MountPointReparseBuffer.SubstituteNameLength;
        }
    } else return hilen_path_error(Text_of_c("not a symbolic link"));
    if ((offset | length) % 2 || base + offset + length > size)
        return hilen_path_error(Text_of_c("invalid symbolic link"));
    const wchar_t *target = (wchar_t *)(storage + base + offset);
    int chars = length / 2;
    if (chars >= 4 && !wcsncmp(target, L"\\??\\", 4)) { target += 4; chars -= 4; }
    int bytes = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, target, chars, NULL, 0, NULL, NULL);
    if (!bytes) return hilen_path_error(Text_of_c("invalid symbolic link target"));
    char *result = calloc(bytes + 1, 1);
    if (!result) hilen_stop("out of memory");
    WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, target, chars, result, bytes, NULL, NULL);
    for (int i = 0; i < bytes; i++) if (result[i] == '\\') result[i] = '/';
    return hilen_path_result(result);
#else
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
#endif
}

static thread_local int file_error = 0;

HILEN_CALL const char *hl_file_problem(void) {
    return strerror(file_error);
}

HILEN_CALL HilenFile *hl_file_open(const char *path, const char *mode) {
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

HILEN_CALL void hl_file_retain(HilenFile *file) {
    atomic_fetch_add(&file->refs, 1);
}

HILEN_CALL int32_t hl_file_close(HilenFile *file) {
    pthread_mutex_lock(&file->lock);
    int status = file->stream ? fclose(file->stream) : 0;
    if (status) file_error = errno;
    file->stream = NULL;
    pthread_mutex_unlock(&file->lock);
    return status;
}

HILEN_CALL void hl_file_drop(HilenFile *file) {
    if (atomic_fetch_sub(&file->refs, 1) != 1) return;
    hl_file_close(file);
    pthread_mutex_destroy(&file->lock);
    free(file);
}

HILEN_CALL int64_t hl_file_read(HilenFile *file, uint8_t *data, size_t count) {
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

HILEN_CALL int32_t hl_file_write(HilenFile *file, const uint8_t *data, size_t count) {
    pthread_mutex_lock(&file->lock);
    int status = -1;
    if (!file->stream) file_error = EBADF;
    else if (!count || fwrite(data, 1, count, file->stream) == count) status = 0;
    else file_error = errno;
    pthread_mutex_unlock(&file->lock);
    return status;
}

HILEN_CALL int64_t hl_file_seek(HilenFile *file, int64_t offset, int32_t origin) {
    static const int origins[] = {SEEK_SET, SEEK_CUR, SEEK_END};
    if (origin < 0 || origin >= 3) {
        file_error = EINVAL;
        return -1;
    }
    pthread_mutex_lock(&file->lock);
    int64_t pos = -1;
    if (!file->stream) file_error = EBADF;
    else {
        if (!fseeko(file->stream, offset, origins[origin])) pos = ftello(file->stream);
        if (pos < 0) file_error = errno;
    }
    pthread_mutex_unlock(&file->lock);
    return pos;
}

HILEN_CALL int32_t hl_file_flush(HilenFile *file) {
    pthread_mutex_lock(&file->lock);
    int status = file->stream ? fflush(file->stream) : -1;
    if (status) file_error = file->stream ? errno : EBADF;
    pthread_mutex_unlock(&file->lock);
    return status;
}

#ifndef _WIN32
#include <sys/file.h>
#endif

HILEN_CALL int32_t hl_file_lock(HilenFile *file, int32_t release, int32_t wait) {
    pthread_mutex_lock(&file->lock);
#ifdef _WIN32
    OVERLAPPED position = {};
    HANDLE handle = file->stream ? (HANDLE)_get_osfhandle(_fileno(file->stream)) : INVALID_HANDLE_VALUE;
    DWORD flags = LOCKFILE_EXCLUSIVE_LOCK | (wait ? 0 : LOCKFILE_FAIL_IMMEDIATELY);
    int status = (release ? UnlockFileEx(handle, 0, MAXDWORD, MAXDWORD, &position) :
                  LockFileEx(handle, flags, 0, MAXDWORD, MAXDWORD, &position)) ? 0 : -1;
    if (status) errno = EACCES;
#else
    int flags = release ? LOCK_UN : LOCK_EX | (wait ? 0 : LOCK_NB);
    int status = file->stream ? flock(fileno(file->stream), flags) : -1;
#endif
    if (status) file_error = file->stream ? errno : EBADF;
    pthread_mutex_unlock(&file->lock);
    return status;
}


HILEN_CALL int32_t hl_file_permissions(const char *path, int64_t mode) {
    if (mode < 0 || mode > 07777) { file_error = EINVAL; return -1; }
    int status = chmod(path, (mode_t)mode);
    if (status) file_error = errno;
    return status;
}

HILEN_CALL const char *hl_temp_path(int32_t folder) {
    static thread_local char path[4096] = {};
#ifdef _WIN32
    char root[MAX_PATH + 1] = {};
    DWORD size = GetTempPathA(sizeof root, root);
    if (size && size < sizeof root && GetTempFileNameA(root, "hil", 0, path)) {
        if (!folder || (DeleteFileA(path) && CreateDirectoryA(path, NULL))) {
            for (char *p = path; *p; p++) if (*p == '\\') *p = '/';
            return path;
        }
    }
    file_error = EIO;
#else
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
#endif
    return "";
}

typedef struct HilenFolder {
    _Atomic int refs;
    pthread_mutex_t lock;
    DIR *dir;
} HilenFolder;

HILEN_CALL HilenFolder *hl_folder_open(const char *path) {
    DIR *dir = opendir(path);
    if (!dir) {
        file_error = errno;
        return NULL;
    }
    HilenFolder *folder = malloc(sizeof *folder);
    if (!folder) {
        closedir(dir);
        file_error = ENOMEM;
        return NULL;
    }
    folder->refs = 1;
    folder->dir = dir;
    file_error = pthread_mutex_init(&folder->lock, NULL);
    if (file_error) {
        closedir(dir);
        free(folder);
        return NULL;
    }
    return folder;
}

HILEN_CALL void hl_folder_retain(HilenFolder *folder) {
    folder->refs++;
}

HILEN_CALL void hl_folder_drop(HilenFolder *folder) {
    if (--folder->refs == 0) {
        closedir(folder->dir);
        pthread_mutex_destroy(&folder->lock);
        free(folder);
    }
}

HILEN_CALL const char *hl_folder_next(HilenFolder *folder) {
    static thread_local char name[4096] = {0};
    pthread_mutex_lock(&folder->lock);
    name[0] = 0;
    for (;;) {
        errno = 0;
        struct dirent *entry = readdir(folder->dir);
        if (!entry) {
            file_error = errno;
            break;
        }
        if (!strcmp(entry->d_name, ".") || !strcmp(entry->d_name, "..")) continue;
        size_t length = strlen(entry->d_name);
        file_error = length >= sizeof name ? ENAMETOOLONG : 0;
        if (!file_error) memcpy(name, entry->d_name, length + 1);
        break;
    }
    pthread_mutex_unlock(&folder->lock);
    return name;
}

HILEN_CALL bool hl_folder_failed(void) { return file_error != 0; }

#ifndef _WIN32
static int64_t modified_ns(const struct stat *info) {
#ifdef __APPLE__
    struct timespec value = info->st_mtimespec;
#else
    struct timespec value = info->st_mtim;
#endif
    return (int64_t)((uint64_t)value.tv_sec * UINT64_C(1000000000) + value.tv_nsec);
}
#endif

HILEN_CALL HilenEntry *hl_entry_info(const char *path) {
    HilenEntry *entry = malloc(sizeof *entry);
    if (!entry) {
        file_error = ENOMEM;
        return NULL;
    }
#ifdef _WIN32
    int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    wchar_t *wide = length ? malloc(length * sizeof *wide) : NULL;
    HANDLE handle = INVALID_HANDLE_VALUE;
    if (wide && MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, wide, length)) {
        handle = CreateFileW(wide, FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                             NULL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    }
    free(wide);
    BY_HANDLE_FILE_INFORMATION info = {0};
    FILE_STANDARD_INFO sizes = {0};
    if (handle == INVALID_HANDLE_VALUE || !GetFileInformationByHandle(handle, &info) ||
        !GetFileInformationByHandleEx(handle, FileStandardInfo, &sizes, sizeof sizes)) {
        if (handle != INVALID_HANDLE_VALUE) CloseHandle(handle);
        free(entry);
        file_error = EACCES;
        return NULL;
    }
    CloseHandle(handle);
    entry->link = (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
    entry->folder = !entry->link && sizes.Directory;
    entry->modified_ns = 0;
    entry->size = sizes.EndOfFile.QuadPart;
    entry->allocated = sizes.AllocationSize.QuadPart;
    entry->device = info.dwVolumeSerialNumber;
    entry->inode = ((uint64_t)info.nFileIndexHigh << 32) | info.nFileIndexLow;
    entry->links = info.nNumberOfLinks;
#else
    struct stat info = {0};
    if (lstat(path, &info)) {
        file_error = errno;
        free(entry);
        return NULL;
    }
    entry->modified_ns = modified_ns(&info);
    entry->size = info.st_size;
    entry->allocated = info.st_blocks * INT64_C(512);
    entry->device = info.st_dev;
    entry->inode = info.st_ino;
    entry->links = info.st_nlink;
    entry->folder = S_ISDIR(info.st_mode);
    entry->link = S_ISLNK(info.st_mode);
#endif
    return entry;
}

HILEN_CALL void hl_entry_free(HilenEntry *entry) { free(entry); }

#ifdef __APPLE__
#include <mach-o/dyld.h>
#endif

HILEN_CALL const char *hl_program_path(void) {
    static thread_local char path[4096] = {0};
#ifdef __APPLE__
    uint32_t size = sizeof path;
    if (!_NSGetExecutablePath(path, &size)) return path;
    file_error = ENAMETOOLONG;
#elif defined(__linux__)
    ssize_t n = readlink("/proc/self/exe", path, sizeof path);
    if (n > 0 && (size_t)n < sizeof path) {
        path[n] = 0;
        return path;
    }
    file_error = n < 0 ? errno : ENAMETOOLONG;
#else
    file_error = ENOSYS;
#endif
    return "";
}

#ifndef _WIN32
static int replacement(const char *path, char *temp, size_t room, struct stat *info) {
    if (lstat(path, info)) {
        file_error = errno;
        return -1;
    }
    if (!S_ISREG(info->st_mode)) {
        file_error = EINVAL;
        return -1;
    }
    int length = snprintf(temp, room, "%s.XXXXXX", path);
    if (length < 0 || (size_t)length >= room) {
        file_error = ENAMETOOLONG;
        return -1;
    }
    int fd = mkstemp(temp);
    if (fd < 0) file_error = errno;
    return fd;
}
#endif

HILEN_CALL bool hl_can_replace(const char *path) {
#ifdef _WIN32
    return false;
#else
    char temp[4096] = {0};
    struct stat info = {0};
    int fd = replacement(path, temp, sizeof temp, &info);
    if (fd < 0) return false;
    close(fd);
    return unlink(temp) == 0;
#endif
}

HILEN_CALL bool hl_replace_file(const char *path, const uint8_t *data, size_t count) {
#ifdef _WIN32
    file_error = ENOSYS;
    return false;
#else
    char temp[4096] = {0};
    struct stat info = {0};
    int fd = replacement(path, temp, sizeof temp, &info);
    if (fd < 0) return false;
    int error = 0;
    while (count) {
        ssize_t n = write(fd, data, count);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) {
            error = n < 0 ? errno : EIO;
            break;
        }
        data += n;
        count -= (size_t)n;
    }
    if (!error && (fchmod(fd, info.st_mode & 0777) || fsync(fd))) error = errno;
    if (close(fd) && !error) error = errno;
    if (!error && !rename(temp, path)) return true;
    file_error = error ? error : errno;
    unlink(temp);
    return false;
#endif
}

HILEN_CALL bool hl_remove_checked(const char *path, uint64_t device, uint64_t inode, int64_t stamp, bool folder) {
#ifdef _WIN32
    file_error = ENOSYS;
    return false;
#else
    if (path[0] != '/' || path[1] == 0) {
        file_error = EINVAL;
        return false;
    }
    char *parts = strdup(path + 1);
    if (!parts) {
        file_error = ENOMEM;
        return false;
    }
    int flags = O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW;
    int parent = open("/", flags);
    int error = parent < 0 ? errno : 0;
    char *name = parts;
    while (!error) {
        char *slash = strchr(name, '/');
        if (slash) *slash = 0;
        if (!*name || !strcmp(name, ".") || !strcmp(name, "..")) {
            error = EINVAL;
            break;
        }
        if (!slash) break;
        int next = openat(parent, name, flags);
        if (next < 0) {
            error = errno;
            break;
        }
        close(parent);
        parent = next;
        name = slash + 1;
    }
    struct stat info = {0};
    if (!error && fstatat(parent, name, &info, AT_SYMLINK_NOFOLLOW)) error = errno;
    if (!error && ((uint64_t)info.st_dev != device || (uint64_t)info.st_ino != inode ||
                   (bool)S_ISDIR(info.st_mode) != folder || (!folder && modified_ns(&info) != stamp))) {
        error = ESTALE;
    }
    if (!error && unlinkat(parent, name, folder ? AT_REMOVEDIR : 0)) error = errno;
    if (parent >= 0) close(parent);
    free(parts);
    file_error = error;
    return !error;
#endif
}

#if defined(__APPLE__) && TARGET_OS_OSX

enum { WATCH_CAPACITY = 4096 };

typedef struct HilenWatch {
    _Atomic int refs;
    pthread_mutex_t lock;
    FSEventStreamRef stream;
    dispatch_queue_t queue;
    char *folder;
    char *name;
    char *events[WATCH_CAPACITY];
    size_t first, count;
    bool rescan;
} HilenWatch;

static void clear_watch(HilenWatch *watch) {
    for (size_t i = 0; i < watch->count; i++)
        free(watch->events[(watch->first + i) % WATCH_CAPACITY]);
    watch->first = 0;
    watch->count = 0;
}

static void watch_events(ConstFSEventStreamRef stream, void *context, size_t count,
                         void *paths, const FSEventStreamEventFlags *flags,
                         const FSEventStreamEventId *ids) {
    (void)stream;
    (void)ids;
    HilenWatch *watch = context;
    char **names = paths;
    size_t root_length = strlen(watch->folder);
    uint32_t structural = kFSEventStreamEventFlagItemCreated |
        kFSEventStreamEventFlagItemRemoved | kFSEventStreamEventFlagItemRenamed |
        kFSEventStreamEventFlagRootChanged;
    uint32_t content = kFSEventStreamEventFlagItemModified |
        kFSEventStreamEventFlagItemInodeMetaMod | kFSEventStreamEventFlagItemCloned;
    pthread_mutex_lock(&watch->lock);
    for (size_t i = 0; i < count; i++) {
        const char *path = names[i];
        if (flags[i] & kFSEventStreamEventFlagMustScanSubDirs) {
            clear_watch(watch);
            watch->rescan = true;
            break;
        }
        if (!(flags[i] & (structural | content))) continue;
        if (flags[i] & kFSEventStreamEventFlagRootChanged) {
            clear_watch(watch);
            watch->rescan = true;
            break;
        }
        if (strncmp(path, watch->folder, root_length)) continue;
        const char *relative = path + root_length;
        if (root_length > 1) {
            if (*relative && *relative != '/') continue;
            if (*relative == '/') relative++;
        }
        if (*watch->name && strcmp(relative, watch->name)) continue;
        size_t length = strlen(path);
        char *event = watch->count == WATCH_CAPACITY ? nullptr : malloc(length + 2);
        if (!event) {
            clear_watch(watch);
            watch->rescan = true;
            break;
        }
        event[0] = flags[i] & structural ? 's' : 'm';
        memcpy(event + 1, path, length + 1);
        watch->events[(watch->first + watch->count++) % WATCH_CAPACITY] = event;
    }
    pthread_mutex_unlock(&watch->lock);
}

static void watch_drained(void *context) { (void)context; }

HILEN_CALL void hl_watch_drop(HilenWatch *watch) {
    if (atomic_fetch_sub(&watch->refs, 1) != 1) return;
    if (watch->stream) {
        FSEventStreamStop(watch->stream);
        FSEventStreamInvalidate(watch->stream);
        dispatch_sync_f(watch->queue, nullptr, watch_drained);
        FSEventStreamRelease(watch->stream);
    }
    if (watch->queue) dispatch_release(watch->queue);
    clear_watch(watch);
    pthread_mutex_destroy(&watch->lock);
    free(watch->folder);
    free(watch->name);
    free(watch);
}

HILEN_CALL HilenWatch *hl_watch_open(const char *folder, const char *name) {
    HilenWatch *watch = calloc(1, sizeof *watch);
    file_error = watch ? pthread_mutex_init(&watch->lock, nullptr) : ENOMEM;
    if (file_error) {
        free(watch);
        return nullptr;
    }
    watch->refs = 1;
    watch->folder = strdup(folder);
    watch->name = strdup(name);
    watch->queue = dispatch_queue_create("dev.hilen.file-watch", DISPATCH_QUEUE_SERIAL);
    if (!watch->folder || !watch->name || !watch->queue) {
        file_error = ENOMEM;
        hl_watch_drop(watch);
        return nullptr;
    }
    CFStringRef root = CFStringCreateWithFileSystemRepresentation(nullptr, folder);
    if (root) {
        CFArrayRef roots = CFArrayCreate(nullptr, (const void **)&root, 1, &kCFTypeArrayCallBacks);
        if (roots) {
            FSEventStreamContext context = {.info = watch};
            watch->stream = FSEventStreamCreate(nullptr, watch_events, &context, roots,
                kFSEventStreamEventIdSinceNow, 0.05, kFSEventStreamCreateFlagFileEvents |
                kFSEventStreamCreateFlagWatchRoot | kFSEventStreamCreateFlagNoDefer);
            CFRelease(roots);
        }
        CFRelease(root);
    }
    if (watch->stream) {
        FSEventStreamSetDispatchQueue(watch->stream, watch->queue);
        if (FSEventStreamStart(watch->stream)) {
            FSEventStreamFlushSync(watch->stream);
            pthread_mutex_lock(&watch->lock);
            clear_watch(watch);
            watch->rescan = false;
            pthread_mutex_unlock(&watch->lock);
            return watch;
        }
    }
    file_error = EIO;
    hl_watch_drop(watch);
    return nullptr;
}

HILEN_CALL void hl_watch_retain(HilenWatch *watch) { atomic_fetch_add(&watch->refs, 1); }

HILEN_CALL const char *hl_watch_next(HilenWatch *watch) {
    static thread_local char value[PATH_MAX + 2];
    pthread_mutex_lock(&watch->lock);
    if (watch->rescan) {
        watch->rescan = false;
        pthread_mutex_unlock(&watch->lock);
        return "r";
    }
    char *event = nullptr;
    if (watch->count) {
        event = watch->events[watch->first];
        watch->first = (watch->first + 1) % WATCH_CAPACITY;
        watch->count--;
    }
    pthread_mutex_unlock(&watch->lock);
    if (!event) return "";
    size_t length = strlen(event);
    if (length >= sizeof value) {
        free(event);
        return "r";
    }
    memcpy(value, event, length + 1);
    free(event);
    return value;
}

#else

HILEN_CALL HilenWatch *hl_watch_open(const char *folder, const char *name) {
    (void)folder;
    (void)name;
    file_error = ENOTSUP;
    return nullptr;
}

HILEN_CALL void hl_watch_retain(HilenWatch *watch) { (void)watch; }
HILEN_CALL void hl_watch_drop(HilenWatch *watch) { (void)watch; }
HILEN_CALL const char *hl_watch_next(HilenWatch *watch) { (void)watch; return ""; }

#endif
