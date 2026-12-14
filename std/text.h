#ifndef MATH_TEXT_H
#define MATH_TEXT_H

#include <stdint.h>

#include "array.h"
#include "option.h"

/* A text owns its bytes: UTF-8 with a 0 byte behind them, so a C call can
   take them as a path. */
typedef struct Text {
    /* The bytes. A text with no room holds no block, its bytes are the
       empty text of `text.c`. Never null in a text, null is the `None` of a
       `Text?`. */
    char *bytes;
    int64_t length;
    /* How many bytes fit in front of the 0 byte, which `+=` fills. */
    int64_t room;
} Text;

Text Text_new(const char *bytes, int64_t length);
Text Text_with_length(int64_t length);
Text Text_of_c(const char *bytes);
Text Text_clone(const Text *text);
void Text_drop(Text text);
int64_t Text_count(const Text *text);
bool Text_is_empty(const Text *text);
int64_t Text_size(const Text *text);
int64_t Text_byte(const Text *text, int64_t at);
bool Text_eq(const Text *first, const Text *second);
bool Text_eq_bytes(const Text *text, const char *bytes, int64_t length);
bool Text_lt(const Text *first, const Text *second);
uint64_t Text_hash(const Text *text);
uint64_t math_hash_text(uint64_t hash, const Text *text);
Text Text_add(const Text *first, const Text *second);
void Text_add_assign(Text *text, const Text *piece);
void Text_add_assign_bytes(Text *text, const char *bytes, int64_t added);
Option_R Text_number(const Text *text);
Array Text_lines(const Text *text);
Array Text_words(const Text *text);
Array Text_split(const Text *text, const Text *separator);
Text Array_join(const Array *list, const Text *separator);
Text Text_trim(const Text *text);
bool Text_contains(const Text *text, const Text *part);
bool Text_starts_with(const Text *text, const Text *part);
bool Text_ends_with(const Text *text, const Text *part);
Text Text_part(const Text *text, int64_t from, int64_t to);
Text math_letter(int64_t code);

/* An array of texts, for the std C that gives one. */
Array math_texts_new();
void math_texts_add(Array *list, const char *bytes, int64_t length);

#endif
