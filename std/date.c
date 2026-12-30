#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE

#include <time.h>

#include "hilen_machine.h"
#include "time.h"

HILEN_CALL int64_t hl_local_zone(int64_t stamp) { return hilen_zone(stamp); }

HILEN_CALL const char* hl_date_format(int64_t stamp, int64_t zone, const char* format) {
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
