#include <stdio.h>
#include <stdlib.h>
#include "../../../std/memory.h"

#ifdef __wasm__
static_assert(sizeof(void *) == 4);
#else
static_assert(sizeof(void *) == 8);
#endif

static void report_lists(void) {
    printf("lists left: %lld\n", (long long)hilen_live);
}

// The browser has no environment variable to enable HILEN_LISTS.
__attribute__((constructor)) static void watch_lists(void) {
    if (atexit(report_lists)) abort();
}
