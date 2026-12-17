#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <execinfo.h>
#include <sys/utsname.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>

#include "memory.h"
#include "system.h"

Array hilen_stack_trace() {
    void *addresses[64] = {};
    int count = backtrace(addresses, 64);
    char **names = backtrace_symbols(addresses, count);
    Array result = hilen_texts_new();
    if (names) {
        for (int i = count - 1; i > 0; i--) {
            hilen_texts_add(&result, names[i], (int64_t)strlen(names[i]));
        }
        free(names);
    }
    return result;
}

void hilen_fail(const char *message) {
    hilen_stop(message);
}

void hilen_refuse_null(const void *address, const char *function) {
    if (address != nullptr) {
        return;
    }
    char message[256] = "";
    snprintf(message, sizeof message,
             "the C function `%s` gave NULL, and its head has no `?` for it", function);
    hilen_stop(message);
}

Text hilen_env(TextView name) {
    if (memchr(name.bytes, 0, (size_t)name.length) != nullptr) {
        return (Text){0};
    }
    Text held = {};
    Text value = Text_of_c(getenv(hilen_terminated(name, &held)));
    Text_drop(held);
    return value;
}

Text hilen_read_line() {
    fflush(stdout);
    char *bytes = nullptr;
    size_t capacity = 0;
    ssize_t got = getline(&bytes, &capacity, stdin);
    if (got < 0) {
        free(bytes);
        return (Text){0};
    }
    size_t length = (size_t)got;
    if (length > 0 && bytes[length - 1] == '\n') {
        length--;
        if (length > 0 && bytes[length - 1] == '\r') {
            length--;
        }
    }
    Text text = Text_new(bytes, (int64_t)length);
    free(bytes);
    return text;
}

void hilen_fail_text(TextView text) {
    hilen_report_failure(text.bytes, text.length);
    fflush(stdout);
    fprintf(stderr, "error: %.*s\n", (int)text.length, text.bytes);
    exit(1);
}

static int hilen_read_all(FILE *file, hilen_bytes *into) {
    char chunk[65536] = {};
    size_t got = 0;
    while ((got = fread(chunk, 1, sizeof chunk, file)) > 0) {
        hilen_add_bytes(into, chunk, got);
    }
    return !ferror(file);
}

Text hilen_read_input() {
    fflush(stdout);
    hilen_bytes content = {nullptr, 0, 0};
    hilen_read_all(stdin, &content);
    Text text = Text_new(content.bytes, (int64_t)content.length);
    free(content.bytes);
    return text;
}

static int64_t hilen_argc = 0;
static char **hilen_argv = nullptr;
static int64_t hilen_skipped = 0;

void hilen_keep_args(int64_t argc, char **argv, int64_t skip) {
    hilen_argc = argc;
    hilen_argv = argv;
    hilen_skipped = skip;
}

Text hilen_command_name() {
    if (hilen_argc == 0) {
        return Text_of_c("program");
    }
    const char *path = hilen_argv[0];
    const char *slash = strrchr(path, '/');
    const char *name = slash == nullptr ? path : slash + 1;
    size_t size = strlen(name);
    const size_t suffix = sizeof(".hl") - 1;
    if (size > suffix && strcmp(name + size - suffix, ".hl") == 0) {
        size -= suffix;
    }
    return Text_new(name, (int64_t)size);
}

Array hilen_args() {
    Array args = hilen_texts_new();
    for (int64_t at = 1 + hilen_skipped; at < hilen_argc; at++) {
        hilen_texts_add(&args, hilen_argv[at], (int64_t)strlen(hilen_argv[at]));
    }
    return args;
}

void hilen_exit(uint8_t code) {
    exit((int)code);
}

Text hilen_platform() {
    struct utsname host = {};
    if (uname(&host) != 0) {
        return Text_of_c("unknown");
    }
    if (strcmp(host.sysname, "Darwin") == 0) {
        return Text_of_c("macos");
    }
    if (strcmp(host.sysname, "Linux") == 0) {
        return Text_of_c("linux");
    }
    return Text_of_c(host.sysname);
}

Result_Text hilen_hostname() {
    struct utsname host = {};
    if (uname(&host) != 0) {
        return (Result_Text){ .tag = RESULT_ERR, .as.Err = { Text_of_c(strerror(errno)) } };
    }
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_of_c(host.nodename) } };
}
