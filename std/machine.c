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
