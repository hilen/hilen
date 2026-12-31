#ifndef HILEN_TEXT_H
#define HILEN_TEXT_H

#include "abi.h"
#include <stddef.h>
#include <stdint.h>

#include "array.h"
#include "option.h"

typedef struct TextView {
    const char* bytes;
    int64_t length;
} TextView;

typedef struct HStorage {
    _Atomic size_t refs;
    size_t capacity;
    char bytes[];
} HStorage;

typedef struct Text {
    union {
        TextView view;
        struct {
            const char* bytes;
            int64_t size;
        };
    };
    HStorage* owner;
} Text;

#if UINTPTR_MAX == UINT64_MAX
static_assert(sizeof(Text) == 24);
#endif

static inline void Text_retain(Text text) {
    if (text.owner) text.owner->refs++;
}

static inline uint8_t Text_byte_at(TextView text, int64_t at, const char* file, int line) {
    if (at < 0 || at >= text.length) {
        h_stop(file, line, "the byte %d is out of range of a text of %d bytes", "", at, text.length, 0);
    }
    return (uint8_t)text.bytes[at];
}

HILEN_CALL TextView Text_range(TextView text, int64_t from, int64_t to, const char* file, int line);
HILEN_CALL int Text_compare(TextView first, TextView second);
HILEN_CALL Text Text_new(const char* bytes, int64_t length);
HILEN_CALL Text Text_try_with_length(int64_t length);
HILEN_CALL Text Text_with_length(int64_t length);
HILEN_CALL Text Text_of_c(const char* bytes);
HILEN_CALL Text Text_clone(TextView text);
HILEN_CALL void Text_drop(Text text);
HILEN_CALL const char* hilen_terminated(TextView text, Text* held);
HILEN_CALL int64_t Text_utf16_length(TextView text);
HILEN_CALL int64_t Text_count(TextView text);
HILEN_CALL bool Text_is_empty(TextView text);
HILEN_CALL int64_t Text_size(TextView text);
HILEN_CALL int64_t Text_byte(TextView text, int64_t at);
HILEN_CALL bool Text_eq(TextView first, TextView second);
HILEN_CALL bool Text_eq_bytes(TextView text, const char* bytes, int64_t length);
HILEN_CALL bool Text_lt(TextView first, TextView second);
HILEN_CALL uint64_t Text_hash(TextView text);
HILEN_CALL uint64_t hilen_hash_text(uint64_t hash, TextView text);
HILEN_CALL Text Text_add(TextView first, TextView second);
HILEN_CALL void Text_add_assign(Text* text, TextView piece);
HILEN_CALL void Text_add_assign_bytes(Text* text, const char* bytes, int64_t added);
HILEN_CALL bool Text_next_line(TextView text, int64_t* at, TextView* piece);
HILEN_CALL bool Text_next_word(TextView text, int64_t* at, TextView* piece);
HILEN_CALL bool Text_next_part(TextView text, TextView separator, int64_t* at, TextView* piece);
HILEN_CALL Text Text_from_bytes_lossy(const Array* bytes);
HILEN_CALL Array Text_bytes(TextView text);
HILEN_CALL Text Text_ascii_case(TextView text, bool upper);
HILEN_CALL void Text_add_letter(Text* text, int64_t code);
HILEN_CALL int64_t hl_case_mapping(int64_t code, int32_t upper);
HILEN_CALL int64_t hl_case_letter(int64_t index, int64_t at);
HILEN_CALL int64_t hl_unicode_flags(int64_t code);
HILEN_CALL Array Text_characters(TextView text);
HILEN_CALL Text Text_trim(TextView text);
HILEN_CALL TextView Text_trim_view(TextView text);
HILEN_CALL int hl_strncmp(const char* first, const char* second, size_t count);
HILEN_CALL size_t hl_span(const char* text, const char* set, bool accept);
HILEN_CALL const char* hl_strstr(const char* text, const char* pattern);
HILEN_CALL int64_t hilen_match(TextView text, TextView pattern, int64_t start);
HILEN_CALL bool Text_starts_with(TextView text, TextView part);
HILEN_CALL bool Text_ends_with(TextView text, TextView part);
HILEN_CALL Text Text_part(TextView text, int64_t from, int64_t to);
HILEN_CALL TextView Text_part_view(TextView text, int64_t from, int64_t to);
HILEN_CALL Text hilen_letter(int64_t code);

HILEN_CALL Array hilen_texts_new();
HILEN_CALL void hilen_texts_add(Array* list, const char* bytes, int64_t length);

#endif
