
typedef struct HilenSqlFile {
    sqlite3_file base;
    int fd;
    int level;
    const char *journal;
} HilenSqlFile;

static int disk_close(sqlite3_file *file) {
    HilenSqlFile *f = (HilenSqlFile *)file;
    f->base.pMethods = NULL;
    return hl_disk_close(f->fd) ? SQLITE_IOERR_CLOSE : SQLITE_OK;
}

static int disk_read(sqlite3_file *file, void *data, int count, sqlite3_int64 offset) {
    int n = hl_disk_read(((HilenSqlFile *)file)->fd, data, count, offset);
    if (n < 0) return SQLITE_IOERR_READ;
    if (n == count) return SQLITE_OK;
    memset((char *)data + n, 0, count - n);
    return SQLITE_IOERR_SHORT_READ;
}

static int disk_write(sqlite3_file *file, const void *data, int count, sqlite3_int64 offset) {
    int rc = hl_disk_write(((HilenSqlFile *)file)->fd, data, count, offset);
    return rc == 0 ? SQLITE_OK : rc > 0 ? SQLITE_FULL : SQLITE_IOERR_WRITE;
}

static int disk_truncate(sqlite3_file *file, sqlite3_int64 size) {
    return hl_disk_truncate(((HilenSqlFile *)file)->fd, size) ? SQLITE_IOERR_TRUNCATE : SQLITE_OK;
}

static int disk_sync(sqlite3_file *file, int flags) {
    HilenSqlFile *f = (HilenSqlFile *)file;
    if (hl_disk_sync(f->fd, (flags & 15) == SQLITE_SYNC_FULL)) return SQLITE_IOERR_FSYNC;
    if (f->journal && hl_disk_sync_parent(f->journal)) return SQLITE_IOERR_DIR_FSYNC;
    f->journal = NULL;
    return SQLITE_OK;
}

static int disk_size(sqlite3_file *file, sqlite3_int64 *size) {
    *size = hl_disk_size(((HilenSqlFile *)file)->fd);
    return *size < 0 ? SQLITE_IOERR_FSTAT : SQLITE_OK;
}

static int disk_range(HilenSqlFile *f, int mode, int64_t start, int count) {
    int rc = hl_disk_range(f->fd, mode, start, count);
    return rc == 0 ? SQLITE_OK : rc > 0 ? SQLITE_BUSY : SQLITE_IOERR_LOCK;
}

static int disk_lock(sqlite3_file *file, int level) {
    HilenSqlFile *f = (HilenSqlFile *)file;
    if (level <= f->level) return SQLITE_OK;
    int rc;
    if (level == SQLITE_LOCK_SHARED) {
        rc = disk_range(f, HL_SHARED, PENDING_BYTE, 1);
        if (rc) return rc;
        rc = disk_range(f, HL_SHARED, SHARED_FIRST, SHARED_SIZE);
        if (disk_range(f, HL_UNLOCK, PENDING_BYTE, 1)) return SQLITE_IOERR_UNLOCK;
    } else if (level == SQLITE_LOCK_RESERVED) {
        rc = disk_range(f, HL_EXCLUSIVE_LOCK, RESERVED_BYTE, 1);
    } else if (level == SQLITE_LOCK_EXCLUSIVE) {
        if (f->level < SQLITE_LOCK_PENDING) {
            rc = disk_range(f, HL_EXCLUSIVE_LOCK, PENDING_BYTE, 1);
            if (rc) return rc;
            // Block new readers while existing readers finish.
            f->level = SQLITE_LOCK_PENDING;
        }
        rc = disk_range(f, HL_EXCLUSIVE_LOCK, SHARED_FIRST, SHARED_SIZE);
    } else {
        return SQLITE_IOERR_LOCK;
    }
    if (!rc) f->level = level;
    return rc;
}

static int disk_unlock(sqlite3_file *file, int level) {
    HilenSqlFile *f = (HilenSqlFile *)file;
    if (f->level <= level) return SQLITE_OK;
    if (level == SQLITE_LOCK_SHARED) {
        if (f->level == SQLITE_LOCK_EXCLUSIVE && disk_range(f, HL_SHARED, SHARED_FIRST, SHARED_SIZE)) return SQLITE_IOERR_RDLOCK;
        if (disk_range(f, HL_UNLOCK, PENDING_BYTE, 2)) return SQLITE_IOERR_UNLOCK;
    } else if (disk_range(f, HL_UNLOCK, PENDING_BYTE, SHARED_SIZE + 2)) {
        return SQLITE_IOERR_UNLOCK;
    }
    f->level = level;
    return SQLITE_OK;
}

static int disk_reserved(sqlite3_file *file, int *out) {
    HilenSqlFile *f = (HilenSqlFile *)file;
    *out = f->level >= SQLITE_LOCK_RESERVED ? 1 : hl_disk_range(f->fd, HL_CHECK_LOCK, RESERVED_BYTE, 1);
    return *out < 0 ? SQLITE_IOERR_CHECKRESERVEDLOCK : SQLITE_OK;
}

static int disk_control(sqlite3_file *file, int op, void *out) {
    if (op != SQLITE_FCNTL_LOCKSTATE) return SQLITE_NOTFOUND;
    *(int *)out = ((HilenSqlFile *)file)->level;
    return SQLITE_OK;
}

static int disk_sector(sqlite3_file *file) { return 4096; }
static int disk_features(sqlite3_file *file) { return 0; }

static int disk_open(sqlite3_vfs *vfs, const char *path, sqlite3_file *file, int flags, int *out) {
    static const sqlite3_io_methods methods = {
        .iVersion = 1, .xClose = disk_close, .xRead = disk_read, .xWrite = disk_write,
        .xTruncate = disk_truncate, .xSync = disk_sync, .xFileSize = disk_size,
        .xLock = disk_lock, .xUnlock = disk_unlock, .xCheckReservedLock = disk_reserved,
        .xFileControl = disk_control, .xSectorSize = disk_sector, .xDeviceCharacteristics = disk_features
    };
    HilenSqlFile *f = (HilenSqlFile *)file;
    *f = (HilenSqlFile){0};
    int mode = 0;
    if (flags & SQLITE_OPEN_READONLY) mode |= HL_READ_ONLY;
    if (flags & SQLITE_OPEN_CREATE) mode |= HL_CREATE;
    if (flags & SQLITE_OPEN_EXCLUSIVE) mode |= HL_EXCLUSIVE;
    if (flags & SQLITE_OPEN_DELETEONCLOSE) mode |= HL_TEMP;
    f->fd = hl_disk_open(path, mode);
    if (f->fd < 0 && (flags & SQLITE_OPEN_MAIN_DB) && (flags & SQLITE_OPEN_READWRITE) && !(mode & HL_EXCLUSIVE)) {
        f->fd = hl_disk_open(path, HL_READ_ONLY);
        flags = (flags & ~(SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE)) | SQLITE_OPEN_READONLY;
    }
    if (f->fd < 0) return SQLITE_CANTOPEN;
    if ((flags & SQLITE_OPEN_CREATE) && (flags & (SQLITE_OPEN_MAIN_JOURNAL | SQLITE_OPEN_SUPER_JOURNAL))) f->journal = path;
    if (out) *out = flags;
    f->base.pMethods = &methods;
    return SQLITE_OK;
}

static int disk_delete(sqlite3_vfs *vfs, const char *path, int sync) {
    int rc = hl_disk_remove(path, sync != 0);
    return rc == 0 ? SQLITE_OK : rc > 0 ? SQLITE_IOERR_DELETE_NOENT : SQLITE_IOERR_DELETE;
}

static int disk_access(sqlite3_vfs *vfs, const char *path, int flags, int *out) {
    *out = hl_disk_access(path, flags);
    return *out < 0 ? SQLITE_IOERR_ACCESS : SQLITE_OK;
}

static int disk_path(sqlite3_vfs *vfs, const char *path, int size, char *out) {
    return hl_disk_path(path, out, size) ? SQLITE_CANTOPEN : SQLITE_OK;
}

static int disk_random(sqlite3_vfs *vfs, int count, char *out) {
    return hl_disk_random(out, count);
}

static int disk_sleep(sqlite3_vfs *vfs, int micros) {
    hl_disk_sleep(micros);
    return micros;
}

static int disk_time64(sqlite3_vfs *vfs, sqlite3_int64 *time) {
    int64_t now = hl_disk_millis();
    if (now < 0) return SQLITE_ERROR;
    *time = now + 210866760000000LL;
    return SQLITE_OK;
}

static int disk_time(sqlite3_vfs *vfs, double *time) {
    sqlite3_int64 millis;
    int rc = disk_time64(vfs, &millis);
    if (!rc) *time = millis / 86400000.0;
    return rc;
}

SQLITE_API int sqlite3_os_init(void) {
    static sqlite3_vfs vfs = {
        .iVersion = 2, .szOsFile = sizeof(HilenSqlFile), .mxPathname = 4096, .zName = "hilen",
        .xOpen = disk_open, .xDelete = disk_delete, .xAccess = disk_access, .xFullPathname = disk_path,
        .xRandomness = disk_random, .xSleep = disk_sleep, .xCurrentTime = disk_time, .xCurrentTimeInt64 = disk_time64
    };
    return sqlite3_vfs_register(&vfs, 1);
}

SQLITE_API int sqlite3_os_end(void) { return SQLITE_OK; }

static int mutex_ready(void) { return SQLITE_OK; }
static sqlite3_mutex *mutex_alloc(int id) { return hl_native_mutex(id); }
static void mutex_free(sqlite3_mutex *m) { hl_native_mutex_free(m); }
static void mutex_enter(sqlite3_mutex *m) { hl_native_mutex_enter(m); }
static void mutex_leave(sqlite3_mutex *m) { hl_native_mutex_leave(m); }
static int mutex_try(sqlite3_mutex *m) { return hl_native_mutex_try(m) ? SQLITE_OK : SQLITE_BUSY; }

static int sqlite_start(void) {
    static bool ready;
    static sqlite3_mutex_methods methods = {
        .xMutexInit = mutex_ready, .xMutexEnd = mutex_ready, .xMutexAlloc = mutex_alloc,
        .xMutexFree = mutex_free, .xMutexEnter = mutex_enter, .xMutexTry = mutex_try, .xMutexLeave = mutex_leave
    };
    void *guard = hl_native_mutex(14);
    hl_native_mutex_enter(guard);
    int rc = SQLITE_OK;
    if (!ready) {
        rc = sqlite3_config(SQLITE_CONFIG_MUTEX, &methods);
        if (rc == SQLITE_OK) rc = sqlite3_initialize();
        ready = rc == SQLITE_OK;
    }
    hl_native_mutex_leave(guard);
    return rc;
}
