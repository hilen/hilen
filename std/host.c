#define _POSIX_C_SOURCE 200809L
#define _DARWIN_C_SOURCE

#include <errno.h>
#include <execinfo.h>
#include <stdlib.h>
#include <string.h>
#include <sys/utsname.h>
#include <syslog.h>
#include <time.h>
#include <unistd.h>

#include "hilen_desktop.h"
#include "system.h"
#include "time.h"
#ifdef __APPLE__
#include <TargetConditionals.h>
#include <math.h>

/* Portable objects can call the Linux spelling for paired sine and cosine. */
void sincos(double angle, double* sine, double* cosine) {
    __sincos(angle, sine, cosine);
}

void sincosf(float angle, float* sine, float* cosine) {
    __sincosf(angle, sine, cosine);
}
#endif

Array hilen_stack_trace() {
    void* addresses[64] = {};
    int count = backtrace(addresses, 64);
    char** names = backtrace_symbols(addresses, count);
    Array result = hilen_texts_new();
    if (names) {
        for (int i = count - 1; i > 0; i--) {
            hilen_texts_add(&result, names[i], (int64_t)strlen(names[i]));
        }
        free(names);
    }
    return result;
}

Text hilen_platform() {
#if defined(__ANDROID__)
    return Text_of_c("android");
#elif defined(__APPLE__) && TARGET_OS_IOS
    return Text_of_c("ios");
#else
    struct utsname host = {};
    if (uname(&host) != 0) {
        return Text_of_c("unknown");
    }
    if (strcmp(host.sysname, "Darwin") == 0) {
        return Text_of_c("macos");
    }
    if (strcmp(host.sysname, "Linux") == 0) {
        return Text_of_c("linux");
    }
    return Text_of_c(host.sysname);
#endif
}

Result_Text hilen_hostname() {
    struct utsname host = {};
    if (uname(&host) != 0) {
        return (Result_Text){ .tag = RESULT_ERR, .as.Err = { Text_of_c(strerror(errno)) } };
    }
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_of_c(host.nodename) } };
}

int64_t hilen_processors() {
    return sysconf(_SC_NPROCESSORS_ONLN);
}

int64_t hilen_zone(int64_t stamp) {
    int64_t whole = stamp / 1000 - (stamp % 1000 < 0);
    time_t seconds = (time_t)whole;
    struct tm utc = {};
    struct tm local = {};
    if (gmtime_r(&seconds, &utc) == nullptr || localtime_r(&seconds, &local) == nullptr) {
        return 0;
    }
    int64_t days = local.tm_yday - utc.tm_yday;
    if (local.tm_year != utc.tm_year) {
        days = local.tm_year > utc.tm_year ? 1 : -1;
    }
    int64_t hours = days * 24 + local.tm_hour - utc.tm_hour;
    int64_t minutes = hours * 60 + local.tm_min - utc.tm_min;
    return minutes * 60 + local.tm_sec - utc.tm_sec;
}

int64_t hilen_local(int year, int month, int day, int hour, int minute, int second) {
    struct tm parts = {
        .tm_year = year, .tm_mon = month, .tm_mday = day,
        .tm_hour = hour, .tm_min = minute, .tm_sec = second, .tm_isdst = -1
    };
    return (int64_t)mktime(&parts) * 1000;
}

HILEN_CALL bool hl_system_log(int32_t level, const char *message) {
    const int priorities[] = {LOG_DEBUG, LOG_DEBUG, LOG_INFO, LOG_WARNING, LOG_ERR};
    if (level < 0 || level >= 5) return false;
    syslog(LOG_USER | priorities[level], "%s", message);
    return true;
}
