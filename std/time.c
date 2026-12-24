#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

#include "memory.h"
#include "thread.h"
#include "time.h"

HILEN_CALL int32_t hl_utc_parts(int64_t seconds, int32_t *parts) {
    time_t stamp = seconds;
    struct tm value = {0};
#ifdef _WIN32
    if (gmtime_s(&value, &stamp)) return 0;
#else
    if (!gmtime_r(&stamp, &value)) return 0;
#endif
    parts[0] = value.tm_year;
    parts[1] = value.tm_mon;
    parts[2] = value.tm_mday;
    parts[3] = value.tm_hour;
    parts[4] = value.tm_min;
    parts[5] = value.tm_sec;
    return 1;
}

HILEN_CALL double hilen_clock() {
    struct timespec now = {};
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (double)now.tv_sec + (double)now.tv_nsec / 1e9;
}

HILEN_CALL void hilen_sleep(double seconds) {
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

static int hilen_time_part(int64_t part, int64_t less) {
    int64_t value = part - less;
    if (value < INT32_MIN || value > INT32_MAX) {
        char message[96] = {};
        snprintf(message, sizeof message, "the part %lld of a time is too big", (long long)part);
        hilen_stop(message);
    }
    return (int)value;
}

HILEN_CALL Time hilen_now() {
    int64_t stamp = hilen_stamp();
    return (Time){ .stamp = stamp, .zone = hilen_zone(stamp) };
}

HILEN_CALL Time hilen_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
               int64_t second) {
    int years = hilen_time_part(year, 1900);
    int months = hilen_time_part(month, 1);
    int days = hilen_time_part(day, 0);
    int hours = hilen_time_part(hour, 0);
    int minutes = hilen_time_part(minute, 0);
    int64_t stamp = hilen_local(years, months, days, hours, minutes, hilen_time_part(second, 0));
    return (Time){ .stamp = stamp, .zone = hilen_zone(stamp) };
}
