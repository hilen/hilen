#include "../std/hilen_net.h"
#include "../std/hilen_sync.h"
#include "../std/time.h"
#include <stdatomic.h>
#define strchr __builtin_strchr
#if !__has_builtin(__builtin_assume)
#define __builtin_assume(condition) ((void)0)
#endif

typedef struct TlsCalendar {
    int tm_year, tm_mon, tm_mday, tm_hour, tm_min, tm_sec;
} TlsCalendar;

static int64_t tls_clock_seconds(int64_t *out) {
    int64_t seconds = hl_disk_millis() / 1000;
    if (out) *out = seconds;
    return seconds;
}
