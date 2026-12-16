#ifndef MATH_TEXT_H
#define MATH_TEXT_H

#include <stdint.h>

#include "array.h"
#include "option.h"

typedef struct TextView {
    const char *bytes;
    int64_t length;
} TextView;

typedef struct Text {
    TextView view;
    int64_t capacity;
} Text;

Text Text_new(const char *bytes, int64_t length);
Text Text_with_length(int64_t length);
Text Text_of_c(const void *bytes);
Text Text_clone(TextView text);
void Text_drop(Text text);
/* The text at an address copied or dropped where it stands, for the
   table of a list of texts. */
void Text_clone_at(void *ptr, const math_type *inner);
void Text_drop_at(void *ptr, const math_type *inner);
bool Text_same_at(const void *first, const void *second);
uint64_t Text_hash_at(const void *ptr);
const char *math_terminated(TextView text, Text *held);
int64_t Text_count(TextView text);
bool Text_is_empty(TextView text);
int64_t Text_size(TextView text);
int64_t Text_byte(TextView text, int64_t at);
bool Text_eq(TextView first, TextView second);
bool Text_eq_bytes(TextView text, const char *bytes, int64_t length);
bool Text_lt(TextView first, TextView second);
uint64_t Text_hash(TextView text);
uint64_t math_hash_text(uint64_t hash, TextView text);
Text Text_add(TextView first, TextView second);
void Text_add_assign(Text *text, TextView piece);
void Text_add_assign_bytes(Text *text, const char *bytes, int64_t added);
Option_R Text_number(TextView text);
Array Text_lines(TextView text);
Array Text_lines_views(TextView text);
Array Text_words(TextView text);
Array Text_words_views(TextView text);
Array Text_split(TextView text, TextView separator);
Array Text_split_views(TextView text, TextView separator);
Text Array_join(const Array *list, TextView separator);
Text Text_trim(TextView text);
TextView Text_trim_view(TextView text);
bool Text_contains(TextView text, TextView part);
bool Text_starts_with(TextView text, TextView part);
bool Text_ends_with(TextView text, TextView part);
Text Text_part(TextView text, int64_t from, int64_t to);
TextView Text_part_view(TextView text, int64_t from, int64_t to);
Text math_letter(int64_t code);

Array math_texts_new();
void math_texts_add(Array *list, const char *bytes, int64_t length);

#endif
