#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE

#include <ctype.h>
#include <time.h>

#include "hilen_machine.h"
#include "time.h"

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
#ifdef _WIN32
    time_t utc = _mkgmtime(&parts);
#else
    time_t utc = timegm(&parts);
#endif
    if (parts.tm_mon != month - 1 || parts.tm_mday != day) return false;
    *stamp = ((int64_t)utc - *zone) * 1000 + ms;
    return true;
}

HILEN_CALL int64_t hl_date_part(const char *input, int32_t offset) {
    int64_t stamp = 0, zone = 0;
    if (!split_date(input, &stamp, &zone)) return INT64_MIN;
    return offset ? zone : stamp;
}

HILEN_CALL int64_t hl_local_zone(int64_t stamp) { return hilen_zone(stamp); }

HILEN_CALL const char *hl_date_format(int64_t stamp, int64_t zone, const char *format) {
    static thread_local char result[4096] = {};
    if (zone < -86400 || zone > 86400) return "";
    time_t seconds = stamp / 1000 - (stamp % 1000 < 0) + zone;
    struct tm parts = {};
#ifdef _WIN32
    if (gmtime_s(&parts, &seconds)) return "";
#else
    if (!gmtime_r(&seconds, &parts)) return "";
    parts.tm_gmtoff = zone;
    parts.tm_zone = zone ? "" : "UTC";
#endif
    if (!strftime(result, sizeof result, format, &parts)) return "";
    return result;
}
