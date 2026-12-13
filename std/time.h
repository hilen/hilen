#ifndef MATH_TIME_H
#define MATH_TIME_H

#include <stdint.h>

typedef struct Time Time;

struct Time {
    int64_t stamp;
    int64_t zone;
};

double math_clock(void);
void math_sleep(double seconds);
Time math_now(void);
Time math_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
               int64_t second);

#endif
