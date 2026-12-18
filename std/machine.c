#define _DARWIN_C_SOURCE
#define _GNU_SOURCE

#include <stdio.h>
#include <signal.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/utsname.h>
#include <time.h>
#include <unistd.h>

#include "hilen_machine.h"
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

void hl_sample_free(MachineSample *s) { free(s); }
const char *hl_os(MachineSample *s) { return s->os; }
const char *hl_version(MachineSample *s) { return s->version; }
const char *hl_architecture(MachineSample *s) { return s->architecture; }
const char *hl_cpu_model(MachineSample *s) { return s->model; }
int64_t hl_logical(MachineSample *s) { return s->logical; }
int64_t hl_physical(MachineSample *s) { return s->physical; }
int64_t hl_memory_total(MachineSample *s) { return s->total; }
int64_t hl_memory_free(MachineSample *s) { return s->free; }
int64_t hl_memory_available(MachineSample *s) { return s->available; }
int64_t hl_resident(MachineSample *s) { return s->resident; }
double hl_uptime(MachineSample *s) { return s->uptime; }
double hl_cpu_seconds(MachineSample *s) { return s->cpu; }
double hl_sample_time(MachineSample *s) { return s->sampled; }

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

extern char **environ;

const char *hl_env_at(int64_t index) {
    if (index < 0) return "";
    for (int64_t i = 0; environ[i]; i++) if (i == index) return environ[i];
    return "";
}

bool hl_executable(const char *path) {
    struct stat status = {};
    return stat(path, &status) == 0 && S_ISREG(status.st_mode) && access(path, X_OK) == 0;
}

const char *hl_account(bool group) {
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

int32_t hl_dimension(int32_t fd, bool width) {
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

bool hl_terminal_raw(bool enable) {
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

#include <ctype.h>
#include <limits.h>

static int digits(const char **at, int n) {
    int value = 0;
    while (n--) {
        if (!isdigit((unsigned char)**at)) return -1;
        value = value * 10 + *(*at)++ - '0';
    }
    return value;
}

static bool split_date(const char *p, int64_t *stamp, int64_t *zone) {
    int year = digits(&p, 4);
    if (year < 1 || *p++ != '-') return false;
    int month = digits(&p, 2);
    if (month < 1 || month > 12 || *p++ != '-') return false;
    int day = digits(&p, 2);
    if (day < 1 || day > 31 || (*p != 'T' && *p != ' ')) return false;
    p++;
    int hour = digits(&p, 2);
    if (hour < 0 || hour > 23 || *p++ != ':') return false;
    int minute = digits(&p, 2);
    if (minute < 0 || minute > 59 || *p++ != ':') return false;
    int second = digits(&p, 2);
    if (second < 0 || second > 59) return false;
    int ms = 0;
    if (*p == '.') {
        p++;
        if (!isdigit((unsigned char)*p)) return false;
        int scale = 100;
        while (isdigit((unsigned char)*p)) {
            ms += (*p++ - '0') * scale;
            scale /= 10;
        }
    }
    *zone = 0;
    if (*p == 'Z') p++;
    else if (*p == '+' || *p == '-') {
        int sign = *p++ == '+' ? 1 : -1;
        int h = digits(&p, 2);
        if (h < 0 || h > 23) return false;
        if (*p == ':') p++;
        int m = digits(&p, 2);
        if (m < 0 || m > 59) return false;
        *zone = sign * (h * 3600 + m * 60);
    } else return false;
    if (*p) return false;
    struct tm parts = {.tm_year = year - 1900, .tm_mon = month - 1, .tm_mday = day,
                       .tm_hour = hour, .tm_min = minute, .tm_sec = second};
    time_t utc = timegm(&parts);
    if (parts.tm_mon != month - 1 || parts.tm_mday != day) return false;
    *stamp = ((int64_t)utc - *zone) * 1000 + ms;
    return true;
}

int64_t hl_date_part(const char *input, bool offset) {
    int64_t stamp = 0, zone = 0;
    if (!split_date(input, &stamp, &zone)) return INT64_MIN;
    return offset ? zone : stamp;
}

int64_t hl_local_zone(int64_t stamp) {
    time_t seconds = stamp / 1000 - (stamp % 1000 < 0);
    struct tm parts = {};
    return localtime_r(&seconds, &parts) ? parts.tm_gmtoff : 0;
}

const char *hl_date_format(int64_t stamp, int64_t zone, const char *format) {
    static thread_local char result[4096] = {};
    if (zone < -86400 || zone > 86400) return "";
    time_t seconds = stamp / 1000 - (stamp % 1000 < 0) + zone;
    struct tm parts = {};
    if (!gmtime_r(&seconds, &parts)) return "";
    parts.tm_gmtoff = zone;
    parts.tm_zone = zone ? "" : "UTC";
    if (!strftime(result, sizeof result, format, &parts)) return "";
    return result;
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

int32_t hl_pty_fd(HilenPty *p, bool slave) { return slave ? p->slave : p->master; }

int64_t hl_pty_read(HilenPty *p, uint8_t *data, size_t count, int32_t timeout) {
    struct pollfd fd = { .fd = p->master, .events = POLLIN };
    int ready = poll(&fd, 1, timeout);
    return ready > 0 ? read(p->master, data, count) : ready;
}

int64_t hl_pty_write(HilenPty *p, const uint8_t *data, size_t count) {
    return write(p->master, data, count);
}

#include <dlfcn.h>

static void *icu_common, *icu_i18n;
static char icu_suffix[16] = {};
static pthread_once_t icu_once = PTHREAD_ONCE_INIT;

static void load_icu(void) {
#ifdef __APPLE__
    icu_common = icu_i18n = dlopen("/usr/lib/libicucore.A.dylib", RTLD_LAZY);
#else
    for (int version = 99; version >= 60; version--) {
        char path[64] = {};
        snprintf(path, sizeof path, "libicuuc.so.%d", version);
        icu_common = dlopen(path, RTLD_LAZY);
        if (!icu_common) continue;
        snprintf(icu_suffix, sizeof icu_suffix, "_%d", version);
        snprintf(path, sizeof path, "libicui18n.so.%d", version);
        icu_i18n = dlopen(path, RTLD_LAZY);
        break;
    }
#endif
}

static void *icu_symbol(const char *name) {
    pthread_once(&icu_once, load_icu);
    void *lib = strncmp(name, "ucal_", 5) ? icu_common : icu_i18n;
    char symbol[96] = {};
    snprintf(symbol, sizeof symbol, "%s%s", name, icu_suffix);
    return lib ? dlsym(lib, symbol) : NULL;
}

static void *open_named_calendar(const char *name) {
    void *(*create)(const uint16_t *, int32_t, const char *, int32_t, int32_t *) = icu_symbol("ucal_open");
    int32_t (*canonical)(const uint16_t *, int32_t, uint16_t *, int32_t, int8_t *, int32_t *) = icu_symbol("ucal_getCanonicalTimeZoneID");
    if (!create || !canonical || !*name || strlen(name) >= 256) return NULL;
    uint16_t id[256] = {}, result[256];
    for (int i = 0; name[i]; i++) id[i] = (unsigned char)name[i];
    int32_t error = 0;
    int8_t known = 0;
    canonical(id, -1, result, 256, &known, &error);
    if (error > 0 || !known) return NULL;
    return create(id, -1, "en", 1, &error);
}

int64_t hl_named_zone(int64_t stamp, const char *name) {
    void (*set)(void *, double, int32_t *) = icu_symbol("ucal_setMillis");
    int32_t (*get)(const void *, int32_t, int32_t *) = icu_symbol("ucal_get");
    void (*release)(void *) = icu_symbol("ucal_close");
    if (!set || !get || !release) return INT64_MAX;
    void *calendar = open_named_calendar(name);
    if (!calendar) return INT64_MAX;
    int32_t error = 0;
    set(calendar, (double)stamp, &error);
    int64_t offset = get(calendar, 15, &error);
    offset += get(calendar, 16, &error);
    release(calendar);
    return error > 0 ? INT64_MAX : offset / 1000;
}

int64_t hl_from_named_local(int64_t wall, const char *name) {
    void (*release)(void *) = icu_symbol("ucal_close");
    void (*attribute)(void *, int32_t, int32_t) = icu_symbol("ucal_setAttribute");
    void (*gregorian)(void *, double, int32_t *) = icu_symbol("ucal_setGregorianChange");
    void (*clear)(void *) = icu_symbol("ucal_clear");
    void (*date)(void *, int32_t, int32_t, int32_t, int32_t, int32_t, int32_t, int32_t *) = icu_symbol("ucal_setDateTime");
    double (*millis)(const void *, int32_t *) = icu_symbol("ucal_getMillis");
    if (!release || !attribute || !gregorian || !clear || !date || !millis) return INT64_MAX;

    int64_t fraction = (wall % 1000 + 1000) % 1000;
    time_t seconds = (wall - fraction) / 1000;
    struct tm parts = {};
    if (!gmtime_r(&seconds, &parts)) return INT64_MAX;
    void *calendar = open_named_calendar(name);
    if (!calendar) return INT64_MAX;

    enum { lenient = 0, repeated_wall_time = 3, wall_time_last = 0, wall_time_first = 1 };
    int32_t error = 0;
    gregorian(calendar, -8640000000000000.0, &error);
    attribute(calendar, lenient, 0);
    double stamps[2] = {};
    int32_t choices[] = {wall_time_last, wall_time_first};
    for (int i = 0; i < 2; i++) {
        attribute(calendar, repeated_wall_time, choices[i]);
        clear(calendar);
        date(calendar, parts.tm_year + 1900, parts.tm_mon, parts.tm_mday, parts.tm_hour, parts.tm_min, parts.tm_sec, &error);
        stamps[i] = millis(calendar, &error);
    }
    release(calendar);
    if (error > 0) return INT64_MAX - 1;
    if (stamps[0] != stamps[1]) return INT64_MAX - 2;
    return (int64_t)stamps[0] + fraction;
}

int64_t hl_unicode(const uint8_t *input, size_t count, int32_t form, uint8_t *output, size_t size) {
    int32_t (*normalize)(const uint16_t *, int32_t, int32_t, int32_t, uint16_t *, int32_t, int32_t *) = icu_symbol("unorm_normalize");
    uint16_t *(*decode)(uint16_t *, int32_t, int32_t *, const char *, int32_t, int32_t *) = icu_symbol("u_strFromUTF8");
    char *(*encode)(char *, int32_t, int32_t *, const uint16_t *, int32_t, int32_t *) = icu_symbol("u_strToUTF8");
    int32_t (*property)(int32_t, int32_t) = icu_symbol("u_getIntPropertyValue");
    if (!normalize || !decode || !encode || !property || count > INT32_MAX / 4) return -1;
    if (!count) return 0;
    int32_t error = 0, length = 0;
    uint16_t *source = calloc(count + 1, sizeof *source);
    if (!source) return -1;
    decode(source, count + 1, &length, (const char *)input, count, &error);
    int64_t result = -1;
    if (error <= 0 && form == 0) {
        result = 0;
        for (int i = 0; i < length; i++) {
            int32_t c = source[i];
            if (c >= 0xd800 && c <= 0xdbff) c = 0x10000 + ((c - 0xd800) << 10) + source[++i] - 0xdc00;
            int category = property(c, 0x1005);
            if (category == 6 || category == 7 || category == 15 || category == 16) continue;
            int width = property(c, 0x1004);
            result += width == 3 || width == 5 ? 2 : 1;
        }
    } else if (error <= 0 && form >= 2 && form <= 5) {
        int32_t n = normalize(source, length, form, 0, NULL, 0, &error);
        if (error == 15 && n > 0 && n < INT32_MAX) {
            uint16_t *buffer = calloc(n + 1, sizeof *buffer);
            if (buffer) {
                error = 0;
                normalize(source, length, form, 0, buffer, n + 1, &error);
                int32_t bytes = 0;
                encode((char *)output, size, &bytes, buffer, n, &error);
                if (error <= 0 || error == 15) result = bytes;
                free(buffer);
            }
        }
    }
    free(source);
    return result;
}
