#ifndef MATH_TEXT_H
#define MATH_TEXT_H

#include <stdint.h>

#include "array.h"
#include "option.h"

struct Text {
    int64_t length;
    /* How many bytes fit in front of the 0 byte, which `+=` fills. */
    int64_t room;
    char bytes[];
};

Text *Text_new(const char *bytes, int64_t length);
Text *Text_with_length(int64_t length);
Text *Text_of_c(const char *bytes);
Text *Text_clone(const Text *text);
void Text_drop(Text *text);
int64_t Text_count(const Text *text);
int64_t Text_is_empty(const Text *text);
int64_t Text_size(const Text *text);
int64_t Text_byte(const Text *text, int64_t at);
int64_t Text_eq(const Text *first, const Text *second);
int64_t Text_eq_bytes(const Text *text, const char *bytes, int64_t length);
int64_t Text_lt(const Text *first, const Text *second);
uint64_t Text_hash(const Text *text);
uint64_t math_hash_text(uint64_t hash, const Text *text);
Text *Text_add(const Text *first, const Text *second);
void Text_add_assign(Text **place, const Text *piece);
void Text_add_assign_bytes(Text **place, const char *bytes, int64_t added);
Option_R Text_number(const Text *text);
Array *Text_lines(const Text *text);
Array *Text_words(const Text *text);
Array *Text_split(const Text *text, const Text *separator);
Text *Text_trim(const Text *text);
int64_t Text_contains(const Text *text, const Text *part);
int64_t Text_starts_with(const Text *text, const Text *part);
int64_t Text_ends_with(const Text *text, const Text *part);
Text *Text_part(const Text *text, int64_t from, int64_t to);
Text *math_letter(int64_t code);

/* An array of texts, for the std C that gives one. */
Array *math_texts_new(void);
void math_texts_add(Array **list, const char *bytes, int64_t length);

#endif
