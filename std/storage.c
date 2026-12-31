#define _GNU_SOURCE
#define _DARWIN_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#ifdef _WIN32
#include <windows.h>
#include <bcrypt.h>
#endif

#include "storage.h"
#include "memory.h"

static pthread_once_t mutex_once = PTHREAD_ONCE_INIT;
static pthread_mutex_t fixed_locks[15] = {0};

static void check_mutex(int status) {
    if (status) hilen_stop("native mutex operation failed");
}

static void init_mutexes(void) {
    for (int i = 2; i < 15; i++) check_mutex(pthread_mutex_init(&fixed_locks[i], nullptr));
}

HILEN_CALL void* hl_native_mutex(int id) {
    if (id >= 2) {
        if (id >= 15) return nullptr;
        check_mutex(pthread_once(&mutex_once, init_mutexes));
        return &fixed_locks[id];
    }
    pthread_mutex_t* lock = malloc(sizeof(*lock));
    if (!lock) return nullptr;
    pthread_mutexattr_t attr = {0};
    check_mutex(pthread_mutexattr_init(&attr));
    if (id == 1) check_mutex(pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE));
    check_mutex(pthread_mutex_init(lock, &attr));
    check_mutex(pthread_mutexattr_destroy(&attr));
    return lock;
}

HILEN_CALL void hl_native_mutex_free(void* lock) {
    check_mutex(pthread_mutex_destroy(lock));
    free(lock);
}

HILEN_CALL void hl_native_mutex_enter(void* lock) {
    check_mutex(pthread_mutex_lock(lock));
}

HILEN_CALL int hl_native_mutex_try(void* lock) {
    int status = pthread_mutex_trylock(lock);
    if (status != EBUSY) check_mutex(status);
    return status == 0;
}

HILEN_CALL void hl_native_mutex_leave(void* lock) {
    check_mutex(pthread_mutex_unlock(lock));
}

HILEN_CALL int64_t hl_disk_millis(void) {
    struct timespec now = {0};
    if (clock_gettime(CLOCK_REALTIME, &now)) return -1;
    return (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

HILEN_CALL void hl_disk_sleep(int micros) {
    struct timespec wait = {.tv_sec = micros / 1000000, .tv_nsec = (micros % 1000000) * 1000};
    while (nanosleep(&wait, &wait) && errno == EINTR) {}
}

#if defined(F_OFD_SETLK) && defined(F_OFD_GETLK)

HILEN_CALL int hl_disk_sync_parent(const char* path) {
    char* parent = strdup(path);
    if (!parent) return -1;
    char* slash = strrchr(parent, '/');
    if (slash) slash[slash == parent] = 0;
    int fd = open(slash ? parent : ".", O_RDONLY | O_CLOEXEC | O_DIRECTORY);
    free(parent);
    if (fd < 0) return -1;
    int status = fsync(fd);
    close(fd);
    return status;
}

HILEN_CALL int hl_disk_open(const char* path, int flags) {
    int fd = 0;
    if (!path) {
        const char* root = getenv("TMPDIR");
        if (!root || !*root) root = "/tmp";
        char name[PATH_MAX] = {0};
        size_t length = strlen(root);
        if (length + sizeof("/hilen.XXXXXX") > sizeof(name)) return -1;
        memcpy(name, root, length);
        memcpy(name + length, "/hilen.XXXXXX", sizeof("/hilen.XXXXXX"));
        fd = mkstemp(name);
        if (fd < 0) return -1;
        if (unlink(name) || fcntl(fd, F_SETFD, FD_CLOEXEC)) {
            close(fd);
            return -1;
        }
        return fd;
    }
    int mode = (flags & HL_READ_ONLY) ? O_RDONLY : O_RDWR;
    if (flags & HL_CREATE) mode |= O_CREAT;
    if (flags & HL_EXCLUSIVE) mode |= O_EXCL;
    do {
        fd = open(path, mode | O_CLOEXEC | O_NOFOLLOW, 0600);
    } while (fd < 0 && errno == EINTR);
    if (fd < 0) return -1;
    struct stat info = {0};
    if (fstat(fd, &info) || !S_ISREG(info.st_mode) || ((flags & HL_TEMP) && unlink(path))) {
        close(fd);
        return -1;
    }
    return fd;
}

HILEN_CALL int hl_disk_close(int fd) {
    return close(fd);
}

HILEN_CALL int hl_disk_read(int fd, void* data, int count, int64_t offset) {
    int done = 0;
    while (done < count) {
        ssize_t n = pread(fd, (char*)data + done, count - done, offset + done);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) return -1;
        if (!n) break;
        done += n;
    }
    return done;
}

HILEN_CALL int hl_disk_write(int fd, const void* data, int count, int64_t offset) {
    int done = 0;
    while (done < count) {
        ssize_t n = pwrite(fd, (const char*)data + done, count - done, offset + done);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return n == 0 || errno == ENOSPC || errno == EDQUOT ? 1 : -1;
        done += n;
    }
    return 0;
}

HILEN_CALL int hl_disk_truncate(int fd, int64_t size) {
    int status = 0;
    do {
        status = ftruncate(fd, size);
    } while (status && errno == EINTR);
    return status;
}

HILEN_CALL int64_t hl_disk_size(int fd) {
    struct stat info = {0};
    return fstat(fd, &info) ? -1 : info.st_size;
}

HILEN_CALL int hl_disk_sync(int fd, bool full) {
#ifdef F_FULLFSYNC
    if (full && !fcntl(fd, F_FULLFSYNC)) return 0;
#endif
    int status = 0;
    do {
        status = fsync(fd);
    } while (status && errno == EINTR);
    return status;
}

HILEN_CALL int hl_disk_range(int fd, int mode, int64_t offset, int count) {
    struct flock range = {
        .l_start = offset, .l_len = count, .l_whence = SEEK_SET,
        .l_type = mode == HL_UNLOCK ? F_UNLCK : mode == HL_SHARED ? F_RDLCK : F_WRLCK
    };
    int status = 0;
    do {
        status = fcntl(fd, mode == HL_CHECK_LOCK ? F_OFD_GETLK : F_OFD_SETLK, &range);
    } while (status < 0 && errno == EINTR);
    if (status < 0) return errno == EAGAIN || errno == EACCES ? 1 : -1;
    return mode == HL_CHECK_LOCK && range.l_type != F_UNLCK;
}

HILEN_CALL int hl_disk_remove(const char* path, bool sync) {
    if (unlink(path)) return errno == ENOENT ? 1 : -1;
    return sync ? hl_disk_sync_parent(path) : 0;
}

HILEN_CALL int hl_disk_access(const char* path, int mode) {
    struct stat info = {0};
    if (stat(path, &info)) return errno == ENOENT ? 0 : -1;
    if (mode == 0) return info.st_size > 0;
    return access(path, mode == 1 ? R_OK | W_OK : R_OK) == 0;
}

HILEN_CALL int hl_disk_path(const char* path, char* out, int size) {
    char resolved[PATH_MAX] = {0};
    const char* leaf = "";
    if (!realpath(path, resolved)) {
        if (errno != ENOENT || strlen(path) >= PATH_MAX) return -1;
        char parent[PATH_MAX] = {0};
        strcpy(parent, path);
        char* slash = strrchr(parent, '/');
        leaf = slash ? path + (slash - parent) + 1 : path;
        if (slash) slash[slash == parent] = 0;
        if (!*leaf || !realpath(slash ? parent : ".", resolved)) return -1;
    }
    size_t n = strlen(resolved);
    if (n + strlen(leaf) + 2 > (size_t)size) return -1;
    memcpy(out, resolved, n);
    if (*leaf && n > 1) out[n++] = '/';
    strcpy(out + n, leaf);
    return 0;
}

HILEN_CALL int hl_disk_random(char* out, int count) {
    int fd = open("/dev/urandom", O_RDONLY | O_CLOEXEC);
    if (fd < 0) return 0;
    int done = 0;
    while (done < count) {
        ssize_t n = read(fd, out + done, count - done);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) break;
        done += n;
    }
    close(fd);
    return done;
}
#else
HILEN_CALL int hl_disk_open(const char* path, int flags) { return -1; }
HILEN_CALL int hl_disk_close(int fd) { return -1; }
HILEN_CALL int hl_disk_read(int fd, void* data, int count, int64_t offset) { return -1; }
HILEN_CALL int hl_disk_write(int fd, const void* data, int count, int64_t offset) { return -1; }
HILEN_CALL int hl_disk_truncate(int fd, int64_t size) { return -1; }
HILEN_CALL int64_t hl_disk_size(int fd) { return -1; }
HILEN_CALL int hl_disk_sync(int fd, bool full) { return -1; }
HILEN_CALL int hl_disk_range(int fd, int mode, int64_t offset, int count) { return -1; }
HILEN_CALL int hl_disk_remove(const char* path, bool sync) { return -1; }
HILEN_CALL int hl_disk_sync_parent(const char* path) { return -1; }
HILEN_CALL int hl_disk_access(const char* path, int mode) { return -1; }
HILEN_CALL int hl_disk_path(const char* path, char* out, int size) { return -1; }
HILEN_CALL int hl_disk_random(char* out, int count) {
#ifdef _WIN32
    if (count > 0 && BCryptGenRandom(nullptr, (PUCHAR)out, (ULONG)count, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0) {
        return count;
    }
#endif
    return 0;
}
#endif
