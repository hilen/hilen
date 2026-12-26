#ifndef HILEN_TIME_H
#define HILEN_TIME_H

#include "abi.h"
#include <stdint.h>

typedef struct Time {
    int64_t stamp;
    int64_t zone;
} Time;

HILEN_CALL double hilen_clock();
HILEN_CALL int32_t hl_utc_parts(int64_t seconds, int32_t *parts);
HILEN_CALL void hilen_sleep(double seconds);
// The offset of local time in seconds at a time in milliseconds.
HILEN_CALL int64_t hilen_zone(int64_t stamp);
// A year counts from 1900 and a month from 0.
HILEN_CALL int64_t hilen_local(int year, int month, int day, int hour, int minute, int second);
HILEN_CALL Time hilen_now();
HILEN_CALL Time hilen_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
               int64_t second);

#endif
