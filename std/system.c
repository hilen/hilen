#define _POSIX_C_SOURCE 200809L

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>

#include "memory.h"
#include "system.h"

/* Stops the program with a message the compiler wrote, like the one for
   a sum that left the range of its type. */
void math_fail(const char *message) {
    math_stop(message);
}

/* The value of the environment variable `name`, nullptr for `None`. No
   variable has a 0 byte in its name. A `Text?` is the address of its
   text, which Math lays out as nullptr for `None`. */
Text *math_env(const Text *name) {
    if (memchr(name->bytes, 0, (size_t)name->length) != nullptr) {
        return nullptr;
    }
    return Text_of_c(getenv(name->bytes));
}

/* The next line of stdin without its `\n` or `\r\n`, nullptr at the end of
   the input. */
Text *math_read_line() {
    fflush(stdout);
    char *bytes = nullptr;
    size_t room = 0;
    ssize_t got = getline(&bytes, &room, stdin);
    if (got < 0) {
        free(bytes);
        return nullptr;
    }
    size_t length = (size_t)got;
    if (length > 0 && bytes[length - 1] == '\n') {
        length--;
        if (length > 0 && bytes[length - 1] == '\r') {
            length--;
        }
    }
    Text *text = Text_new(bytes, (int64_t)length);
    free(bytes);
    return text;
}

/* Stops the program with the letters of a text as the message, like the
   reason of an `Err` that reached `main`. */
void math_fail_text(const Text *text) {
    fflush(stdout);
    fprintf(stderr, "error: %.*s\n", (int)text->length, text->bytes);
    exit(1);
}

/* Reads all of a file into `into`. 0 on a fault. */
static int math_read_all(FILE *file, math_bytes *into) {
    char chunk[65536];
    size_t got;
    while ((got = fread(chunk, 1, sizeof chunk, file)) > 0) {
        math_add_bytes(into, chunk, got);
    }
    return !ferror(file);
}

/* Every byte of stdin that is left. A fault of the read ends it like the
   end of the input does. */
Text *math_read_input() {
    fflush(stdout);
    math_bytes content = {nullptr, 0, 0};
    math_read_all(stdin, &content);
    Text *text = Text_new(content.bytes, (int64_t)content.length);
    free(content.bytes);
    return text;
}

/* The arguments the C `main` got. The first word is the path of the
   program, and `skipped` more words in front are no arguments of it, like
   the number of the test in a program of tests. */
static int64_t math_argc = 0;
static char **math_argv = nullptr;
static int64_t math_skipped = 0;

void math_keep_args(int64_t argc, char **argv, int64_t skip) {
    math_argc = argc;
    math_argv = argv;
    math_skipped = skip;
}

/* The arguments of the program, each a text. */
Array *math_args() {
    Array *args = math_texts_new();
    for (int64_t at = 1 + math_skipped; at < math_argc; at++) {
        math_texts_add(&args, math_argv[at], (int64_t)strlen(math_argv[at]));
    }
    return args;
}

/* Ends the program with an exit code. What it printed comes out first. */
void math_exit(uint8_t code) {
    exit((int)code);
}

