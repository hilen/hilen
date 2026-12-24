#define _DARWIN_C_SOURCE
#define _GNU_SOURCE

#include <stdio.h>
#include <signal.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include "hilen_machine.h"
#ifdef _WIN32
#include <windows.h>
#include <time.h>

#else
#include <sys/resource.h>
#include <sys/utsname.h>
#include <time.h>
#include <unistd.h>

#include "time.h"

#ifdef __APPLE__
#include <mach/mach.h>
#include <sys/sysctl.h>

static bool platform_sample(MachineSample *s) {
    strcpy(s->os, "macOS");
    size_t size = sizeof s->version;
    if (sysctlbyname("kern.osproductversion", s->version, &size, NULL, 0)) return false;
    size = sizeof s->model;
    if (sysctlbyname("machdep.cpu.brand_string", s->model, &size, NULL, 0)) {
        size = sizeof s->model;
        if (sysctlbyname("hw.model", s->model, &size, NULL, 0)) return false;
    }
    int cores = 0;
    size = sizeof cores;
    if (sysctlbyname("hw.physicalcpu", &cores, &size, NULL, 0)) return false;
    s->physical = cores;
    size = sizeof s->total;
    if (sysctlbyname("hw.memsize", &s->total, &size, NULL, 0)) return false;
    vm_statistics64_data_t vm = {};
    mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
    mach_port_t host = mach_host_self();
    kern_return_t result = host_statistics64(host, HOST_VM_INFO64, (host_info64_t)&vm, &count);
    mach_port_deallocate(mach_task_self(), host);
    if (result != KERN_SUCCESS) return false;
    s->free = (int64_t)vm.free_count * vm_page_size;
    s->available = s->free + (int64_t)vm.inactive_count * vm_page_size;
    mach_task_basic_info_data_t task = {};
    count = MACH_TASK_BASIC_INFO_COUNT;
    if (task_info(mach_task_self(), MACH_TASK_BASIC_INFO, (task_info_t)&task, &count) != KERN_SUCCESS) return false;
    s->resident = task.resident_size;
    s->uptime = clock_gettime_nsec_np(CLOCK_MONOTONIC) / 1e9;
    return true;
}
#elif defined(__linux__)
static void label(char *dest, char *line) {
    line += strspn(line, " \t\"");
    size_t length = strcspn(line, "\r\n\"");
    if (length > 255) length = 255;
    memcpy(dest, line, length);
    dest[length] = 0;
}

static bool platform_sample(MachineSample *s) {
    char line[1024] = {};
    FILE *f = fopen("/etc/os-release", "r");
    if (f) {
        while (fgets(line, sizeof line, f)) {
            if (!strncmp(line, "NAME=", 5)) label(s->os, line + 5);
            if (!strncmp(line, "VERSION_ID=", 11)) label(s->version, line + 11);
        }
        fclose(f);
    }
    long pages = sysconf(_SC_PAGESIZE);
    f = fopen("/proc/self/statm", "r");
    if (!f) return false;
    long resident = 0;
    bool ok = fscanf(f, "%*s %ld", &resident) == 1;
    fclose(f);
    if (!ok || pages <= 0) return false;
    s->resident = resident * pages;
    f = fopen("/proc/meminfo", "r");
    if (!f) return false;
    while (fgets(line, sizeof line, f)) {
        long kb = 0;
        if (sscanf(line, "MemTotal: %ld", &kb) == 1) s->total = kb * 1024;
        if (sscanf(line, "MemFree: %ld", &kb) == 1) s->free = kb * 1024;
        if (sscanf(line, "MemAvailable: %ld", &kb) == 1) s->available = kb * 1024;
    }
    fclose(f);
    struct timespec boot = {};
    if (!s->total || clock_gettime(CLOCK_BOOTTIME, &boot)) return false;
    s->uptime = boot.tv_sec + boot.tv_nsec / 1e9;
    f = fopen("/proc/cpuinfo", "r");
    if (f) {
        int package = 0, core = 0;
        uint64_t *ids = calloc(s->logical, sizeof *ids);
        while (fgets(line, sizeof line, f)) {
            char *colon = strchr(line, ':');
            if (!colon) continue;
            if (!strncmp(line, "model name", 10)) label(s->model, colon + 1);
            if (!strncmp(line, "physical id", 11)) package = atoi(colon + 1);
            if (ids && !strncmp(line, "core id", 7) && sscanf(colon + 1, "%d", &core) == 1) {
                uint64_t id = ((uint64_t)package << 32) | (uint32_t)core;
                int64_t i = 0;
                while (i < s->physical && ids[i] != id) i++;
                if (i == s->physical && i < s->logical) ids[s->physical++] = id;
            }
        }
        free(ids);
        fclose(f);
    }
    return true;
}
#else
static bool platform_sample(MachineSample *s) { return false; }
#endif

void hl_sample_free(MachineSample *s) { free(s); }

MachineSample *hl_sample() {
    struct utsname host = {};
    struct rusage usage = {};
    if (uname(&host) || getrusage(RUSAGE_SELF, &usage)) return NULL;
    MachineSample *s = calloc(1, sizeof *s);
    if (!s) return NULL;
    s->sampled = hilen_clock();
    s->cpu = usage.ru_utime.tv_sec + usage.ru_stime.tv_sec +
             (usage.ru_utime.tv_usec + usage.ru_stime.tv_usec) / 1e6;
    snprintf(s->architecture, sizeof s->architecture, "%s", host.machine);
    snprintf(s->os, sizeof s->os, "%s", host.sysname);
    snprintf(s->version, sizeof s->version, "%s", host.release);
    s->logical = sysconf(_SC_NPROCESSORS_ONLN);
    if (s->logical < 1 || !platform_sample(s)) {
        free(s);
        return NULL;
    }
    return s;
}

static pthread_mutex_t shutdown_lock = PTHREAD_MUTEX_INITIALIZER;
static volatile sig_atomic_t caught_signal = 0;
static struct sigaction old_term = {}, old_int = {};
static bool watching = false;

static void shutdown_notice(int signal_number) {
    caught_signal = signal_number;
}

int32_t hl_watch_shutdown() {
    pthread_mutex_lock(&shutdown_lock);
    if (!watching) {
        struct sigaction action = {.sa_handler = shutdown_notice, .sa_flags = SA_RESTART};
        sigemptyset(&action.sa_mask);
        caught_signal = 0;
        if (!sigaction(SIGTERM, &action, &old_term)) {
            if (!sigaction(SIGINT, &action, &old_int)) watching = true;
            else sigaction(SIGTERM, &old_term, NULL);
        }
    }
    int result = watching ? 0 : -1;
    pthread_mutex_unlock(&shutdown_lock);
    return result;
}

int32_t hl_shutdown_signal() { return caught_signal; }

void hl_restore_signals() {
    pthread_mutex_lock(&shutdown_lock);
    if (watching) {
        sigaction(SIGTERM, &old_term, NULL);
        sigaction(SIGINT, &old_int, NULL);
        watching = false;
        caught_signal = 0;
    }
    pthread_mutex_unlock(&shutdown_lock);
}

#include <errno.h>
#include <grp.h>
#include <poll.h>
#include <pwd.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <termios.h>

bool hl_executable(const char *path) {
    struct stat status = {};
    return stat(path, &status) == 0 && S_ISREG(status.st_mode) && access(path, X_OK) == 0;
}

const char *hl_account(int32_t group) {
    static thread_local char buf[16384] = {};
    if (group) {
        struct group item = {}, *found = NULL;
        if (!getgrgid_r(getgid(), &item, buf, sizeof buf, &found) && found) return item.gr_name;
    } else {
        struct passwd item = {}, *found = NULL;
        if (!getpwuid_r(getuid(), &item, buf, sizeof buf, &found) && found) return item.pw_name;
    }
    return "";
}

int32_t hl_dimension(int32_t fd, int32_t width) {
    struct winsize size = {};
    if (ioctl(fd, TIOCGWINSZ, &size)) return -1;
    return width ? size.ws_col : size.ws_row;
}

static struct termios saved_mode = {};
static bool raw_active = 0;
static pthread_mutex_t mode_lock = PTHREAD_MUTEX_INITIALIZER;

static void restore_mode(void) {
    if (raw_active && !tcsetattr(0, TCSANOW, &saved_mode)) raw_active = false;
}

bool hl_terminal_raw(int32_t enable) {
    pthread_mutex_lock(&mode_lock);
    bool ok = false;
    if (!enable) {
        restore_mode();
        ok = !raw_active;
    } else if (!raw_active && !tcgetattr(0, &saved_mode)) {
        static bool registered = false;
        if (!registered) registered = atexit(restore_mode) == 0;
        struct termios mode = saved_mode;
        cfmakeraw(&mode);
        if (registered && !tcsetattr(0, TCSANOW, &mode)) ok = raw_active = true;
    }
    pthread_mutex_unlock(&mode_lock);
    return ok;
}

int32_t hl_key(int32_t timeout) {
    struct pollfd p = {.fd = 0, .events = POLLIN};
    int ready = poll(&p, 1, timeout);
    if (!ready) return -2;
    unsigned char byte = 0;
    if (ready < 0 || read(0, &byte, 1) != 1) return -1;
    return byte;
}

const char *hl_background(int32_t timeout) {
    static thread_local char reply[128] = {};
    reply[0] = 0;
    if (!isatty(1) || timeout < 1 || !hl_terminal_raw(true)) return reply;
    if (write(1, "\033]11;?\007", 7) == 7) {
        double end = hilen_clock() + timeout / 1000.0;
        for (size_t i = 0; i + 1 < sizeof reply; i++) {
            double left = end - hilen_clock();
            if (left <= 0) break;
            int c = hl_key((int)(left * 1000 + 1));
            if (c < 0) break;
            if (c == 7 || c == 92) {
                reply[i && reply[i-1] == 27 ? i-1 : i] = 0;
                if (hl_terminal_raw(false) && !strncmp(reply, "\033]11;rgb:", 9)) return reply + 9;
                return "";
            }
            reply[i] = (char)c;
        }
    }
    hl_terminal_raw(false);
    return "";
}

#include <fcntl.h>
#include <poll.h>
#include <stdatomic.h>
#ifdef __APPLE__
#include <util.h>
#else
#include <pty.h>
#endif

struct HilenPty {
    _Atomic int refs;
    int master, slave;
};

HilenPty *hl_pty_open(void) {
    HilenPty *p = malloc(sizeof *p);
    if (!p) return NULL;
    if (openpty(&p->master, &p->slave, NULL, NULL, NULL)) {
        free(p);
        return NULL;
    }
    p->refs = 1;
    if (fcntl(p->master, F_SETFD, FD_CLOEXEC) || fcntl(p->slave, F_SETFD, FD_CLOEXEC)) {
        hl_pty_drop(p);
        return NULL;
    }
    return p;
}

void hl_pty_retain(HilenPty *p) { p->refs++; }

void hl_pty_drop(HilenPty *p) {
    if (--p->refs == 0) {
        close(p->master);
        close(p->slave);
        free(p);
    }
}

int32_t hl_pty_fd(HilenPty *p, int32_t slave) { return slave ? p->slave : p->master; }

int64_t hl_pty_read(HilenPty *p, uint8_t *data, size_t count, int32_t timeout) {
    struct pollfd fd = { .fd = p->master, .events = POLLIN };
    int ready = poll(&fd, 1, timeout);
    return ready > 0 ? read(p->master, data, count) : ready;
}

int64_t hl_pty_write(HilenPty *p, const uint8_t *data, size_t count) {
    return write(p->master, data, count);
}

#endif

HILEN_CALL HilenVolume *hl_volume_next(HilenVolume *v) {
    HilenVolume *next = v->next;
    free(v->source);
    free(v->mount);
    free(v->format);
    free(v);
    return next;
}

#if defined(__APPLE__) || (defined(__linux__) && !defined(__ANDROID__))
#include <sys/stat.h>
#include <sys/statvfs.h>
#ifdef __APPLE__
#include <sys/mount.h>
#else
#include <mntent.h>
#endif

static bool add_volume(HilenVolume **head, const char *source, const char *path, const char *format) {
    struct stat id = {0};
    struct statvfs space = {0};
    if (stat(path, &id) || !S_ISDIR(id.st_mode) || statvfs(path, &space)) return true;
    HilenVolume *v = calloc(1, sizeof *v);
    if (!v) return false;
    v->source = strdup(source);
    v->mount = strdup(path);
    v->format = strdup(format);
    if (!v->source || !v->mount || !v->format) {
        hl_volume_next(v);
        return false;
    }
    v->device = id.st_dev;
    v->total = (int64_t)(space.f_blocks * (uint64_t)space.f_frsize);
    v->available = (int64_t)(space.f_bavail * (uint64_t)space.f_frsize);
    if (v->available < 0) v->available = 0;
    v->read_only = (space.f_flag & ST_RDONLY) != 0;
    v->next = *head;
    *head = v;
    return true;
}

HILEN_CALL HilenVolume *hl_volumes(void) {
    HilenVolume *head = NULL;
    bool ok = true;
#ifdef __APPLE__
    int count = getfsstat(NULL, 0, MNT_NOWAIT);
    if (count < 1) return NULL;
    struct statfs *entries = calloc(count, sizeof *entries);
    if (!entries) return NULL;
    int read_count = getfsstat(entries, (int)(count * sizeof *entries), MNT_NOWAIT);
    for (int i = 0; ok && i < read_count && i < count; i++) {
        struct statfs *m = &entries[i];
        ok = add_volume(&head, m->f_mntfromname, m->f_mntonname, m->f_fstypename);
    }
    free(entries);
#else
    FILE *mounts = setmntent("/proc/self/mounts", "r");
    if (!mounts) return NULL;
    struct mntent m = {0};
    char buffer[65536] = {0};
    while (ok && getmntent_r(mounts, &m, buffer, sizeof buffer)) {
        ok = add_volume(&head, m.mnt_fsname, m.mnt_dir, m.mnt_type);
    }
    if (ferror(mounts)) ok = false;
    endmntent(mounts);
#endif
    if (!ok) {
        while (head) head = hl_volume_next(head);
    }
    return head;
}
#else
HILEN_CALL HilenVolume *hl_volumes(void) { return NULL; }
#endif
