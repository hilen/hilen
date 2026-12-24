#include <windows.h>
#include <stdatomic.h>
#include <stdlib.h>
#include "core.h"
#include "entry.h"

int main(int argc, char **argv) {
    return hilen_app_main(argc, argv);
}

static atomic_bool returned = false;

static void check_return(void) {
    if (!returned) {
        hl_flush(HILEN_STREAM_OUTPUT);
        hl_flush(HILEN_STREAM_ERRORS);
        _exit(1);
    }
}

HILEN_CALL void h_test_expect_error(void) {
    if (atexit(check_return)) exit(1);
}

HILEN_CALL void h_test_complete(void) {
    returned = true;
}

static void CALLBACK expired(void *data, BOOLEAN fired) {
    _exit(124);
}

HILEN_CALL void h_test_limit(unsigned seconds) {
    HANDLE timer = NULL;
    if (!CreateTimerQueueTimer(&timer, NULL, expired, NULL, seconds * 1000, 0, WT_EXECUTEONLYONCE)) exit(1);
}
