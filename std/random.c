#define _POSIX_C_SOURCE 200809L

#include <time.h>
#include <unistd.h>

#include "random.h"

static thread_local uint64_t math_chance = 0;
static thread_local int math_chance_set = 0;

void math_seed(uint64_t start) {
    math_chance = start;
    math_chance_set = 1;
}

double math_random() {
    if (!math_chance_set) {
        struct timespec now = {};
        clock_gettime(CLOCK_REALTIME, &now);
        uint64_t nanos = (uint64_t)now.tv_sec * 1000000000u + (uint64_t)now.tv_nsec;
        math_seed(nanos ^ ((uint64_t)getpid() << 32));
    }
    math_chance += 0x9e3779b97f4a7c15u;
    uint64_t value = math_chance;
    value = (value ^ (value >> 30)) * 0xbf58476d1ce4e5b9u;
    value = (value ^ (value >> 27)) * 0x94d049bb133111ebu;
    value ^= value >> 31;
    return (double)(value >> 11) * 0x1p-53;
}
