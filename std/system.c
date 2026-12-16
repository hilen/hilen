#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <sys/utsname.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>

#include "memory.h"
#include "system.h"

void math_fail(const char *message) {
    math_stop(message);
}

void math_refuse_null(const void *address, const char *function) {
    if (address != nullptr) {
        return;
    }
    char message[256] = "";
    snprintf(message, sizeof message,
             "the C function `%s` gave NULL, and its head has no `?` for it", function);
    math_stop(message);
}

Text math_env(TextView name) {
    if (memchr(name.bytes, 0, (size_t)name.length) != nullptr) {
        return (Text){0};
    }
    Text held = {};
    Text value = Text_of_c(getenv(math_terminated(name, &held)));
    Text_drop(held);
    return value;
}

Text math_read_line() {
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

void math_fail_text(TextView text) {
    fflush(stdout);
    fprintf(stderr, "error: %.*s\n", (int)text.length, text.bytes);
    exit(1);
}

static int math_read_all(FILE *file, math_bytes *into) {
    char chunk[65536] = {};
    size_t got = 0;
    while ((got = fread(chunk, 1, sizeof chunk, file)) > 0) {
        math_add_bytes(into, chunk, got);
    }
    return !ferror(file);
}

Text math_read_input() {
    fflush(stdout);
    math_bytes content = {nullptr, 0, 0};
    math_read_all(stdin, &content);
    Text text = Text_new(content.bytes, (int64_t)content.length);
    free(content.bytes);
    return text;
}

static int64_t math_argc = 0;
static char **math_argv = nullptr;
static int64_t math_skipped = 0;

void math_keep_args(int64_t argc, char **argv, int64_t skip) {
    math_argc = argc;
    math_argv = argv;
    math_skipped = skip;
}

Text math_command_name() {
    if (math_argc == 0) {
        return Text_of_c("program");
    }
    const char *path = math_argv[0];
    const char *slash = strrchr(path, '/');
    const char *name = slash == nullptr ? path : slash + 1;
    size_t size = strlen(name);
    if (size > 5 && strcmp(name + size - 5, ".math") == 0) {
        size -= 5;
    }
    return Text_new(name, (int64_t)size);
}

Array math_args() {
    Array args = math_texts_new();
    for (int64_t at = 1 + math_skipped; at < math_argc; at++) {
        math_texts_add(&args, math_argv[at], (int64_t)strlen(math_argv[at]));
    }
    return args;
}

void math_exit(uint8_t code) {
    exit((int)code);
}

Text math_platform() {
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

Result_Text math_hostname() {
    struct utsname host = {};
    if (uname(&host) != 0) {
        return (Result_Text){ .tag = RESULT_ERR, .as.Err = { Text_of_c(strerror(errno)) } };
    }
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { Text_of_c(host.nodename) } };
}
