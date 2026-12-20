#ifndef HILEN_WINDOWS_FILE_LOCK_H
#define HILEN_WINDOWS_FILE_LOCK_H

#include <windows.h>
#include <io.h>

#define LOCK_EX 2

static inline int flock(int fd, int operation) {
    OVERLAPPED position = {};
    HANDLE handle = (HANDLE)_get_osfhandle(fd);
    return operation == LOCK_EX && LockFileEx(handle, LOCKFILE_EXCLUSIVE_LOCK, 0,
                                               MAXDWORD, MAXDWORD, &position) ? 0 : -1;
}

#endif
