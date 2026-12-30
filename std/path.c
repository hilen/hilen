#define _DEFAULT_SOURCE

#ifdef _WIN32
#include <windows.h>
#include <shlwapi.h>
#else
#include <fnmatch.h>
#endif

#include "file.h"

HILEN_CALL bool hl_file_matches(const char* pattern, const char* path) {
#ifdef _WIN32
    return PathMatchSpecA(path, pattern);
#else
    return fnmatch(pattern, path, FNM_PATHNAME) == 0;
#endif
}
