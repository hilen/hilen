#define _DEFAULT_SOURCE

#ifdef _WIN32
#include <windows.h>
#include <shlwapi.h>
#else
#include <fnmatch.h>
#endif

#include "file.h"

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

HILEN_CALL Text hilen_file_name(TextView path) {
    path = hilen_trim_slashes(path);
    int64_t start = hilen_name_start(path);
    return Text_new(path.bytes + start, path.length - start);
}

HILEN_CALL Text hilen_parent_folder(TextView path) {
    path.length = hilen_name_start(hilen_trim_slashes(path));
    return path.length == 0 ? Text_of_c(".") : Text_clone(hilen_trim_slashes(path));
}

HILEN_CALL Text hilen_extension(TextView path) {
    path = hilen_trim_slashes(path);
    int64_t start = hilen_name_start(path);
    for (int64_t at = path.length - 1; at > start; at--) {
        if (path.bytes[at] == '.') {
            return Text_new(path.bytes + at + 1, path.length - at - 1);
        }
    }
    return Text_of_c("");
}

HILEN_CALL bool hl_file_matches(const char *pattern, const char *path) {
#ifdef _WIN32
    return PathMatchSpecA(path, pattern);
#else
    return fnmatch(pattern, path, FNM_PATHNAME) == 0;
#endif
}
