#ifndef HILEN_TIME_H
#define HILEN_TIME_H

#include <stdint.h>

typedef struct Time {
    int64_t stamp;
    int64_t zone;
} Time;

double hilen_clock();
void hilen_sleep(double seconds);
Time hilen_now();
Time hilen_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
               int64_t second);

#endif
