#define _POSIX_C_SOURCE 200809L

#include <time.h>
#include <unistd.h>

#include "random.h"

/* Numbers of chance. Each number is made from a state of 64 bits, which
   a step moves on. A program that never calls `seed` starts from the
   clock, so each run gets other numbers. */

static uint64_t math_chance = 0;
static int math_chance_set = 0;

/* Makes the numbers of `random` start again from the bits of `start`. */
void math_seed(uint64_t start) {
    math_chance = start;
    math_chance_set = 1;
}

/* A real number from 0 up to 1, never 1 itself. */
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
    /* The top 53 bits, as many as a real holds exactly. */
    return (double)(value >> 11) * 0x1p-53;
}

