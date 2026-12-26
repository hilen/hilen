#ifndef HILEN_STORAGE_H
#define HILEN_STORAGE_H

#include "abi.h"
#include <stdint.h>

typedef enum HilenOpen : int32_t {
    HL_READ_ONLY = 1, HL_CREATE = 2, HL_EXCLUSIVE = 4, HL_TEMP = 8
} HilenOpen;

typedef enum HilenRange : int32_t {
    HL_UNLOCK, HL_SHARED, HL_EXCLUSIVE_LOCK, HL_CHECK_LOCK
} HilenRange;

HILEN_CALL int hl_disk_open(const char *path, int flags);
HILEN_CALL int hl_disk_close(int fd);
HILEN_CALL int hl_disk_read(int fd, void *data, int count, int64_t offset);
HILEN_CALL int hl_disk_write(int fd, const void *data, int count, int64_t offset);
HILEN_CALL int hl_disk_truncate(int fd, int64_t size);
HILEN_CALL int64_t hl_disk_size(int fd);
HILEN_CALL int hl_disk_sync(int fd, bool full);
HILEN_CALL int hl_disk_range(int fd, int mode, int64_t offset, int count);
HILEN_CALL int hl_disk_remove(const char *path, bool sync);
HILEN_CALL int hl_disk_sync_parent(const char *path);
HILEN_CALL int hl_disk_access(const char *path, int mode);
HILEN_CALL int hl_disk_path(const char *path, char *out, int size);
HILEN_CALL int hl_disk_random(char *out, int count);
HILEN_CALL int64_t hl_disk_millis(void);
HILEN_CALL void hl_disk_sleep(int micros);
HILEN_CALL void *hl_native_mutex(int id);
HILEN_CALL void hl_native_mutex_free(void *lock);
HILEN_CALL void hl_native_mutex_enter(void *lock);
HILEN_CALL int hl_native_mutex_try(void *lock);
HILEN_CALL void hl_native_mutex_leave(void *lock);

#endif
