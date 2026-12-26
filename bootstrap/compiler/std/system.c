#define _POSIX_C_SOURCE 200809L

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>

#include "hilen_machine.h"
#include "memory.h"
#include "system.h"

#ifndef _WIN32
#include <unistd.h>
extern char **environ;
int32_t hl_getpid(void) { return getpid(); }
uint32_t hl_getuid(void) { return getuid(); }
uint32_t hl_getgid(void) { return getgid(); }
int32_t hl_setenv(const char *name, const char *value, int32_t replace) { return setenv(name, value, replace); }
int32_t hl_unsetenv(const char *name) { return unsetenv(name); }
int32_t hl_isatty(int32_t fd) { return isatty(fd); }
#endif

HILEN_CALL const char *hl_env_at(int64_t index) {
    if (index < 0) return "";
    for (int64_t i = 0; environ[i]; i++) if (i == index) return environ[i];
    return "";
}

HILEN_CALL void hilen_fail(const char *message) {
    hilen_stop(message);
}

HILEN_CALL void hilen_refuse_null(const void *address, const char *function) {
    if (address != nullptr) {
        return;
    }
    char message[256] = "";
    snprintf(message, sizeof message,
             "the C function `%s` gave NULL, and its head has no `?` for it", function);
    hilen_stop(message);
}

HILEN_CALL Text hilen_env(TextView name) {
    if (memchr(name.bytes, 0, (size_t)name.length) != nullptr) {
        return (Text){0};
    }
    Text held = {};
    Text value = Text_of_c(getenv(hilen_terminated(name, &held)));
    Text_drop(held);
    return value;
}

HILEN_CALL Text hilen_read_line() {
    fflush(stdout);
    char *bytes = nullptr;
#ifdef _WIN32
    hilen_bytes line = {};
    int c = 0;
    while ((c = fgetc(stdin)) != EOF) {
        char byte = (char)c;
        hilen_add_bytes(&line, &byte, 1);
        if (c == '\n') break;
    }
    bytes = line.bytes;
    ssize_t got = line.length ? (ssize_t)line.length : -1;
#else
    size_t capacity = 0;
    ssize_t got = getline(&bytes, &capacity, stdin);
#endif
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

HILEN_CALL void hilen_fail_text(TextView text) {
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

HILEN_CALL Text hilen_read_input() {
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

HILEN_CALL void hilen_keep_args(int64_t argc, char **argv, int64_t skip) {
    hilen_argc = argc;
    hilen_argv = argv;
    hilen_skipped = skip;
}

HILEN_CALL Text hilen_command_name() {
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

HILEN_CALL Array hilen_args() {
    Array args = hilen_texts_new();
    for (int64_t at = 1 + hilen_skipped; at < hilen_argc; at++) {
        hilen_texts_add(&args, hilen_argv[at], (int64_t)strlen(hilen_argv[at]));
    }
    return args;
}

HILEN_CALL void hilen_exit(int32_t code) {
    exit((uint8_t)code);
}
