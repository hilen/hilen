#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"
#include "text.h"

/* Texts. A value of Math holds the address of a Text, which only that
   value owns and frees. The bytes are UTF-8 with a 0 byte behind them, so a
   C call can take them as a path. */

static size_t math_text_bytes(int64_t room) {
    return sizeof(Text) + (size_t)room + 1;
}

Text *Text_with_length(int64_t length) {
    Text *text = math_take(math_text_bytes(length));
    text->length = length;
    text->room = length;
    text->bytes[length] = 0;
    math_live++;
    return text;
}

Text *Text_new(const char *bytes, int64_t length) {
    Text *text = Text_with_length(length);
    if (length > 0) {
        memcpy(text->bytes, bytes, (size_t)length);
    }
    return text;
}

Text *Text_of_c(const char *bytes) {
    if (bytes == nullptr) {
        return nullptr;
    }
    return Text_new(bytes, (int64_t)strlen(bytes));
}

/* A copy of a text, which shares nothing with it. */
Text *Text_clone(const Text *text) {
    if (text == nullptr) {
        return nullptr;
    }
    math_clones++;
    return Text_new(text->bytes, text->length);
}

void Text_drop(Text *text) {
    if (text == nullptr) {
        return;
    }
    math_give(text, math_text_bytes(text->room));
    math_live--;
}

/* The text whose address stands at `place`. */
static Text *math_text_in(const void *place) {
    Text *text;
    memcpy(&text, place, sizeof text);
    return text;
}

bool Text_eq(const Text *first, const Text *second) {
    return first == second || (first->length == second->length &&
                                memcmp(first->bytes, second->bytes, (size_t)first->length) == 0);
}

/* The order of 2 texts by their bytes: below 0 when the first goes in
   front, 0 when they are the same. A text that starts another one goes
   in front of it. */
static int math_compare(const Text *first, const Text *second) {
    int64_t shared = first->length < second->length ? first->length : second->length;
    int found = memcmp(first->bytes, second->bytes, (size_t)shared);
    if (found != 0) {
        return found;
    }
    return (first->length > second->length) - (first->length < second->length);
}

/* The bytes of `first` go in front of the ones of `second`. */
bool Text_lt(const Text *first, const Text *second) {
    return math_compare(first, second) < 0;
}

/* The methods of a text. */

int64_t Text_count(const Text *text) {
    int64_t letters = 0;
    for (int64_t at = 0; at < text->length; at++) {
        /* A letter of UTF-8 is 1 first byte and the bytes of the form
           10xxxxxx behind it. */
        letters += ((unsigned char)text->bytes[at] & 0xC0) != 0x80;
    }
    return letters;
}

bool Text_is_empty(const Text *text) {
    return text->length == 0;
}

/* `+=`: `added` bytes at `bytes` behind the ones of `text`, which the
   place of `text` gives up. The text grows where it is, into room that
   doubles when it is full, so a text that grows piece by piece is copied
   only a few times. The bytes may be the ones of `text` itself. */
void Text_add_assign_bytes(Text **place, const char *bytes, int64_t added) {
    Text *text = *place;
    if (added == 0) {
        return;
    }
    int64_t length = text->length + added;
    int64_t before = text->length;
    if (length <= text->room) {
        memcpy(text->bytes + before, bytes, (size_t)added);
    } else {
        int64_t room = text->room < 16 ? 32 : text->room * 2;
        if (room < length) {
            room = length;
        }
        int same = bytes == text->bytes;
        Text *grown =
            math_retake(text, math_text_bytes(text->room), math_text_bytes(room));
        grown->room = room;
        memcpy(grown->bytes + before, same ? grown->bytes : bytes, (size_t)added);
        text = grown;
    }
    text->length = length;
    text->bytes[length] = 0;
    *place = text;
}

void Text_add_assign(Text **place, const Text *piece) {
    Text_add_assign_bytes(place, piece->bytes, piece->length);
}

/* 1 when the text holds exactly the `length` bytes at `bytes`. */
bool Text_eq_bytes(const Text *text, const char *bytes, int64_t length) {
    return text->length == length && memcmp(text->bytes, bytes, (size_t)length) == 0;
}

Text *Text_add(const Text *first, const Text *second) {
    Text *text = Text_with_length(first->length + second->length);
    memcpy(text->bytes, first->bytes, (size_t)first->length);
    memcpy(text->bytes + first->length, second->bytes, (size_t)second->length);
    return text;
}

static int math_digits(const char **at) {
    const char *start = *at;
    while (**at >= '0' && **at <= '9') {
        (*at)++;
    }
    return *at > start;
}

/* The number a text is: `Some` with the number, or `None`. A number is
   written as in Math, with a sign in front if any, or as `print` writes one
   that has no end, `inf` or `nan`. */
Option_R Text_number(const Text *text) {
    Option_R none = {.tag = 1};
    if (strlen(text->bytes) != (size_t)text->length) {
        return none;
    }
    const char *start = text->bytes;
    const char *at = start;
    if (*at == '+' || *at == '-') {
        at++;
    }
    if (strcmp(at, "inf") != 0 && strcmp(at, "nan") != 0) {
        if (!math_digits(&at)) {
            return none;
        }
        if (*at == '.') {
            at++;
            if (!math_digits(&at)) {
                return none;
            }
        }
        if (*at == 'e' || *at == 'E') {
            at++;
            if (*at == '+' || *at == '-') {
                at++;
            }
            if (!math_digits(&at)) {
                return none;
            }
        }
        if (*at != 0) {
            return none;
        }
    }
    return (Option_R){.tag = 0, .as.Some._0 = strtod(start, nullptr)};
}

static void math_text_up(void *element) {
    Text *copy = Text_clone(math_text_in(element));
    memcpy(element, &copy, sizeof copy);
}

static void math_text_down(void *element) {
    Text_drop(math_text_in(element));
}

/* The table of an array of texts. */
static const math_type math_texts_type = {8,    0,    0,    8,    math_text_up,
                                                math_text_down, nullptr, nullptr, nullptr, nullptr};

/* A new empty array of texts. */
Array *math_texts_new() {
    return Array_new(0, &math_texts_type);
}

void math_texts_add(Array **list, const char *bytes, int64_t length) {
    Text *text = Text_new(bytes, length);
    Array_append(list, &math_texts_type, &text);
}

static int math_blank(char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}

/* The lines of a text, without their ends. An end is `\n` or `\r\n`, and
   the end of the last line is no start of 1 more. */
Array *Text_lines(const Text *text) {
    Array *lines = math_texts_new();
    int64_t start = 0;
    for (int64_t at = 0; at <= text->length; at++) {
        if (at < text->length && text->bytes[at] != '\n') {
            continue;
        }
        if (at == text->length && at == start) {
            break;
        }
        int64_t end = at;
        if (end > start && text->bytes[end - 1] == '\r') {
            end--;
        }
        math_texts_add(&lines, text->bytes + start, end - start);
        start = at + 1;
    }
    return lines;
}

/* The words of a text: the pieces between spaces, tabs and ends of
   lines. */
Array *Text_words(const Text *text) {
    Array *words = math_texts_new();
    int64_t at = 0;
    while (at < text->length) {
        while (at < text->length && math_blank(text->bytes[at])) {
            at++;
        }
        int64_t start = at;
        while (at < text->length && !math_blank(text->bytes[at])) {
            at++;
        }
        if (at > start) {
            math_texts_add(&words, text->bytes + start, at - start);
        }
    }
    return words;
}

/* The pieces of a text between each 2 places of `separator`, empty ones
   too. An empty separator gives each letter. */
Array *Text_split(const Text *text, const Text *separator) {
    Array *pieces = math_texts_new();
    int64_t width = separator->length;
    if (width == 0) {
        int64_t start = 0;
        for (int64_t at = 1; at <= text->length; at++) {
            if (at == text->length || ((unsigned char)text->bytes[at] & 0xC0) != 0x80) {
                math_texts_add(&pieces, text->bytes + start, at - start);
                start = at;
            }
        }
        return pieces;
    }
    int64_t start = 0;
    int64_t at = 0;
    while (at + width <= text->length) {
        if (memcmp(text->bytes + at, separator->bytes, (size_t)width) == 0) {
            math_texts_add(&pieces, text->bytes + start, at - start);
            at += width;
            start = at;
        } else {
            at++;
        }
    }
    math_texts_add(&pieces, text->bytes + start, text->length - start);
    return pieces;
}

/* The text without the spaces, tabs and ends of lines at its 2 ends. */
Text *Text_trim(const Text *text) {
    int64_t start = 0;
    int64_t end = text->length;
    while (start < end && math_blank(text->bytes[start])) {
        start++;
    }
    while (end > start && math_blank(text->bytes[end - 1])) {
        end--;
    }
    return Text_new(text->bytes + start, end - start);
}

bool Text_contains(const Text *text, const Text *part) {
    for (int64_t at = 0; at + part->length <= text->length; at++) {
        if (memcmp(text->bytes + at, part->bytes, (size_t)part->length) == 0) {
            return true;
        }
    }
    return false;
}

bool Text_starts_with(const Text *text, const Text *part) {
    return part->length <= text->length &&
           memcmp(text->bytes, part->bytes, (size_t)part->length) == 0;
}

bool Text_ends_with(const Text *text, const Text *part) {
    int64_t from = text->length - part->length;
    return from >= 0 && memcmp(text->bytes + from, part->bytes, (size_t)part->length) == 0;
}

/* Bytes. Each function checks that a place is in range. */

int64_t Text_size(const Text *text) {
    return text->length;
}

int64_t Text_byte(const Text *text, int64_t at) {
    if (at < 0 || at >= text->length) {
        char message[128];
        snprintf(message, sizeof message, "the byte %lld is out of range of a text of %lld bytes",
                 (long long)at, (long long)text->length);
        math_stop(message);
    }
    return (unsigned char)text->bytes[at];
}

/* A byte in the middle of a letter, which is no first byte of one. */
static int math_inside_letter(const Text *text, int64_t at) {
    return at < text->length && ((unsigned char)text->bytes[at] & 0xC0) == 0x80;
}

/* The bytes from `from` to `to`, both in. With `to` below `from` there are
   none. A part that cuts a letter stops the program, so every text stays
   UTF-8. */
Text *Text_part(const Text *text, int64_t from, int64_t to) {
    if (to < from) {
        return Text_with_length(0);
    }
    char message[160];
    if (from < 0 || to >= text->length) {
        snprintf(message, sizeof message,
                 "the part %lld to %lld is out of range of a text of %lld bytes", (long long)from,
                 (long long)to, (long long)text->length);
        math_stop(message);
    }
    int64_t start = from;
    int64_t end = to + 1;
    if (math_inside_letter(text, start) || math_inside_letter(text, end)) {
        snprintf(message, sizeof message, "the part %lld to %lld of a text cuts a letter",
                 (long long)from, (long long)to);
        math_stop(message);
    }
    return Text_new(text->bytes + start, end - start);
}

/* The text of the letter with the number `code`, in UTF-8. */
Text *math_letter(int64_t code) {
    if (code < 0 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
        char message[96];
        snprintf(message, sizeof message, "%lld is the number of no letter", (long long)code);
        math_stop(message);
    }
    uint32_t number = (uint32_t)code;
    char bytes[4];
    int64_t length;
    if (number < 0x80) {
        bytes[0] = (char)number;
        length = 1;
    } else if (number < 0x800) {
        bytes[0] = (char)(0xC0 | (number >> 6));
        bytes[1] = (char)(0x80 | (number & 0x3F));
        length = 2;
    } else if (number < 0x10000) {
        bytes[0] = (char)(0xE0 | (number >> 12));
        bytes[1] = (char)(0x80 | ((number >> 6) & 0x3F));
        bytes[2] = (char)(0x80 | (number & 0x3F));
        length = 3;
    } else {
        bytes[0] = (char)(0xF0 | (number >> 18));
        bytes[1] = (char)(0x80 | ((number >> 12) & 0x3F));
        bytes[2] = (char)(0x80 | ((number >> 6) & 0x3F));
        bytes[3] = (char)(0x80 | (number & 0x3F));
        length = 4;
    }
    return Text_new(bytes, length);
}


static uint64_t math_mix(uint64_t hash, uint64_t bits) {
    hash ^= bits + 0x9e3779b97f4a7c15u + (hash << 6) + (hash >> 2);
    hash ^= hash >> 31;
    hash *= 0xbf58476d1ce4e5b9u;
    hash ^= hash >> 29;
    return hash;
}

/* The hash so far, `hash`, with the bytes of a text. */
uint64_t math_hash_text(uint64_t hash, const Text *text) {
    uint64_t letters = 0xcbf29ce484222325u;
    for (int64_t at = 0; at < text->length; at++) {
        letters ^= (unsigned char)text->bytes[at];
        letters *= 0x100000001b3u;
    }
    return math_mix(hash, letters);
}

uint64_t Text_hash(const Text *text) {
    return math_hash_text(MATH_HASH_START, text);
}
