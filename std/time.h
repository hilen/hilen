#ifndef HILEN_TIME_H
#define HILEN_TIME_H

#include <stdint.h>

typedef struct Time {
    int64_t stamp;
    int64_t zone;
} Time;

double hilen_clock();
void hilen_sleep(double seconds);
// The offset of local time in seconds at a time in milliseconds.
int64_t hilen_zone(int64_t stamp);
// A year counts from 1900 and a month from 0.
int64_t hilen_local(int year, int month, int day, int hour, int minute, int second);
Time hilen_now();
Time hilen_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
               int64_t second);

#endif
