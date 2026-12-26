#ifndef HILEN_FAILURE_H
#define HILEN_FAILURE_H

#include <stddef.h>
#include <stdint.h>

#include "core.h"
#include "memory.h"

/* Fills to with a message. Each %s takes name and each %d the next number. */
[[maybe_unused]] static size_t h_message(char *to, size_t room, const char *message, const char *name, const int64_t *numbers) {
    size_t used = 0;
    for (; *message; message++) {
        char digits[24] = {0};
        const char *part = message;
        size_t size = 1;
        if (*message == '%') {
            message++;
            if (*message == 's') {
                part = name;
                size = __builtin_strlen(name);
            } else {
                int64_t number = *numbers++;
                uint64_t left = number < 0 ? -(uint64_t)number : (uint64_t)number;
                size_t at = sizeof digits;
                do digits[--at] = (char)('0' + left % 10); while (left /= 10);
                if (number < 0) digits[--at] = '-';
                part = digits + at;
                size = sizeof digits - at;
            }
        }
        if (size > room - used) size = room - used;
        __builtin_memcpy(to + used, part, size);
        used += size;
    }
    return used;
}

/* Stops the program with the place in the Hilen source that failed. */
[[noreturn, maybe_unused]] static void h_stop(const char *file, int line, const char *message, const char *name, int64_t first, int64_t second, int64_t third) {
    char text[1024] = {0};
    if (!file) {
        h_message(text, sizeof text - 1, message, name, (int64_t[]){first, second, third});
        hilen_stop(text);
    }
    const char *folder = __builtin_strrchr(file, '/');
    size_t size = h_message(text, sizeof text, "%s:%d: ", folder ? folder + 1 : file, (int64_t[]){line});
    size_t whole = size + h_message(text + size, sizeof text - size - 1, message, name, (int64_t[]){first, second, third});
    hilen_report_failure(text + size, whole - size);
    hl_flush(HILEN_STREAM_OUTPUT);
    text[whole] = '\n';
    hl_write(HILEN_STREAM_ERRORS, text, whole + 1);
    hl_exit(1);
}

#define h_error(why) h_stop(__FILE__, __LINE__, "%s", why, 0, 0, 0)

#endif
