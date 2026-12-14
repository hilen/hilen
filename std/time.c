#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

#include "memory.h"
#include "time.h"

/* Time. A moment is the milliseconds since 1970-01-01 00:00 in UTC. */

/* The seconds of a clock that only goes on, also when the time of the
   system is set back. */
double math_clock() {
    struct timespec now = {};
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (double)now.tv_sec + (double)now.tv_nsec / 1e9;
}

/* Waits the seconds. A number that is not above 0 waits nothing. */
void math_sleep(double seconds) {
    if (!(seconds > 0)) {
        return;
    }
    /* About 31 million years, so the seconds fit into a time_t. */
    if (seconds > 1e15) {
        seconds = 1e15;
    }
    struct timespec wait = {};
    wait.tv_sec = (time_t)seconds;
    wait.tv_nsec = (long)((seconds - (double)wait.tv_sec) * 1e9);
    while (nanosleep(&wait, &wait) == -1 && errno == EINTR) {
    }
}

static int64_t math_stamp() {
    struct timespec now = {};
    clock_gettime(CLOCK_REALTIME, &now);
    return (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

/* The seconds the clock of this place is ahead of UTC at a moment. The
   field tm_gmtoff that says it is no part of POSIX, so the 2 clocks are
   compared. */
static int64_t math_zone(int64_t stamp) {
    int64_t whole = stamp / 1000 - (stamp % 1000 < 0);
    time_t seconds = (time_t)whole;
    struct tm utc = {};
    struct tm local = {};
    if (gmtime_r(&seconds, &utc) == nullptr || localtime_r(&seconds, &local) == nullptr) {
        return 0;
    }
    int64_t days = local.tm_yday - utc.tm_yday;
    /* The 2 clocks are at most a day apart, so another year is the day
       next to it. */
    if (local.tm_year != utc.tm_year) {
        days = local.tm_year > utc.tm_year ? 1 : -1;
    }
    int64_t hours = days * 24 + local.tm_hour - utc.tm_hour;
    int64_t minutes = hours * 60 + local.tm_min - utc.tm_min;
    return minutes * 60 + local.tm_sec - utc.tm_sec;
}

/* A part of a date as the int of struct tm. A part too big for an int
   stops the program. */
static int math_time_part(int64_t part, int64_t less) {
    int64_t value = part - less;
    if (value < INT32_MIN || value > INT32_MAX) {
        char message[96] = {};
        snprintf(message, sizeof message, "the part %lld of a time is too big", (long long)part);
        math_stop(message);
    }
    return (int)value;
}

/* The moment of a date on the clock of this place. A part past its end
   goes on into the next part, like the 32nd day of a month into the next
   month. */
static int64_t math_local(int64_t year, int64_t month, int64_t day, int64_t hour,
                          int64_t minute, int64_t second) {
    struct tm parts = {};
    memset(&parts, 0, sizeof parts);
    parts.tm_year = math_time_part(year, 1900);
    parts.tm_mon = math_time_part(month, 1);
    parts.tm_mday = math_time_part(day, 0);
    parts.tm_hour = math_time_part(hour, 0);
    parts.tm_min = math_time_part(minute, 0);
    parts.tm_sec = math_time_part(second, 0);
    /* The system says if summer time holds on that date. */
    parts.tm_isdst = -1;
    return (int64_t)mktime(&parts) * 1000;
}


/* The `Time` of now, on the clock of this place. */
Time math_now() {
    int64_t stamp = math_stamp();
    return (Time){ .stamp = stamp, .zone = math_zone(stamp) };
}

/* The `Time` of a date, on the clock of this place. */
Time math_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
               int64_t second) {
    int64_t stamp = math_local(year, month, day, hour, minute, second);
    return (Time){ .stamp = stamp, .zone = math_zone(stamp) };
}
