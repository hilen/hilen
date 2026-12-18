#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

#include "memory.h"
#include "thread.h"
#include "time.h"

double hilen_clock() {
    struct timespec now = {};
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (double)now.tv_sec + (double)now.tv_nsec / 1e9;
}

void hilen_sleep(double seconds) {
    if (!(seconds > 0)) {
        return;
    }
    if (seconds > 1e15) {
        seconds = 1e15;
    }
    if (hilen_task_pause(seconds, true)) {
        return;
    }
    struct timespec wait = {};
    wait.tv_sec = (time_t)seconds;
    wait.tv_nsec = (long)((seconds - (double)wait.tv_sec) * 1e9);
    while (nanosleep(&wait, &wait) == -1 && errno == EINTR) {
    }
}

static int64_t hilen_stamp() {
    struct timespec now = {};
    clock_gettime(CLOCK_REALTIME, &now);
    return (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

static int64_t hilen_zone(int64_t stamp) {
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

static int hilen_time_part(int64_t part, int64_t less) {
    int64_t value = part - less;
    if (value < INT32_MIN || value > INT32_MAX) {
        char message[96] = {};
        snprintf(message, sizeof message, "the part %lld of a time is too big", (long long)part);
        hilen_stop(message);
    }
    return (int)value;
}

static int64_t hilen_local(int64_t year, int64_t month, int64_t day, int64_t hour,
                          int64_t minute, int64_t second) {
    struct tm parts = {};
    memset(&parts, 0, sizeof parts);
    parts.tm_year = hilen_time_part(year, 1900);
    parts.tm_mon = hilen_time_part(month, 1);
    parts.tm_mday = hilen_time_part(day, 0);
    parts.tm_hour = hilen_time_part(hour, 0);
    parts.tm_min = hilen_time_part(minute, 0);
    parts.tm_sec = hilen_time_part(second, 0);
    parts.tm_isdst = -1;
    return (int64_t)mktime(&parts) * 1000;
}

Time hilen_now() {
    int64_t stamp = hilen_stamp();
    return (Time){ .stamp = stamp, .zone = hilen_zone(stamp) };
}

Time hilen_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
               int64_t second) {
    int64_t stamp = hilen_local(year, month, day, hour, minute, second);
    return (Time){ .stamp = stamp, .zone = hilen_zone(stamp) };
}
