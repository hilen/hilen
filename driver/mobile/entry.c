#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include "entry.h"
#include "std/core.h"
#include "std/memory.h"

// Keep platform diagnostics out of the program's output.
static FILE *output, *errors;

void hl_write(int32_t stream, const char *bytes, size_t count) {
    fwrite(bytes, 1, count, stream == HILEN_STREAM_ERRORS ? errors : output);
}

void hl_flush(int32_t stream) {
    fflush(stream == HILEN_STREAM_ERRORS ? errors : output);
}

int hilen_mobile_run(const char *folder, int workers, int diagnostics) {
    if (chdir(folder) || setenv("TMPDIR", folder, 1)) return -1;
    unlink("status");
    if (workers > 0) {
        char value[16];
        snprintf(value, sizeof value, "%d", workers);
        if (setenv("HILEN_WORKERS", value, 1)) return -1;
    }
    output = fopen("output.txt", "w");
    if (!output) return -1;
    errors = fopen("errors.txt", "w");
    if (!errors) { fclose(output); return -1; }
    setvbuf(output, NULL, _IOLBF, 0);
    setvbuf(errors, NULL, _IONBF, 0);
    hilen_count_heaps = diagnostics != 0;
    int status = hilen_mobile_main();
    if (diagnostics) fprintf(errors, "lists left: %lld\n", (long long)hilen_live);
    fflush(output);
    fflush(errors);
    FILE *file = fopen("status.tmp", "w");
    if (!file) return -1;
    fprintf(file, "%d\n", status);
    if (fclose(file) || rename("status.tmp", "status")) return -1;
    return status;
}
