#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "callbacks.h"
#include "memory.h"
#include "result.h"
#include "text.h"
#include "unicode.h"

static char hilen_empty_text[1] = "";

HILEN_CALL Array Text_bytes(TextView text) {
    Array bytes = Array_new(text.length, &(hilen_type){ .size = 1 });
    if (text.length > 0) {
        memcpy(bytes.data, text.bytes, (size_t)text.length);
    }
    return bytes;
}

static bool hilen_valid_utf8(const Array *bytes) {
    const uint8_t *data = bytes->data;
    int64_t at = 0;
    while (at < bytes->count) {
        if (bytes->count - at >= 8) {
            uint64_t word = 0;
            memcpy(&word, data + at, sizeof word);
            if (!(word & UINT64_C(0x8080808080808080))) {
                at += 8;
                continue;
            }
        }
        uint8_t first = data[at++];
        if (first < 0x80) {
            continue;
        }
        if (first < 0xc2 || first > 0xf4) {
            return false;
        }
        int extra = first < 0xe0 ? 1 : first < 0xf0 ? 2 : 3;
        if (bytes->count - at < extra) {
            return false;
        }
        uint8_t second = data[at];
        if ((first == 0xe0 && second < 0xa0) || (first == 0xed && second >= 0xa0) ||
            (first == 0xf0 && second < 0x90) || (first == 0xf4 && second >= 0x90)) {
            return false;
        }
        for (int i = 0; i < extra; i++) {
            if ((data[at++] & 0xc0) != 0x80) {
                return false;
            }
        }
    }
    return true;
}

HILEN_CALL Result_Text Text_from_bytes(const Array *bytes) {
    if (!hilen_valid_utf8(bytes)) {
        return (Result_Text){ .tag = RESULT_ERR, .as.Err = { Text_of_c("invalid UTF-8") } };
    }
    Text text = Text_new((const char *)bytes->data, bytes->count);
    return (Result_Text){ .tag = RESULT_OK, .as.Ok = { text } };
}

static HStorage *hilen_text_storage(uint64_t capacity) {
    if (capacity > SIZE_MAX - sizeof(HStorage) - 1) hilen_stop("text too large");
    HStorage *storage = malloc(sizeof *storage + capacity + 1);
    if (!storage) return nullptr;
    storage->refs = 1;
    storage->capacity = capacity;
    hilen_live++;
    return storage;
}

HILEN_CALL Text Text_try_with_length(int64_t length) {
    if (!length) return (Text){.bytes = hilen_empty_text};
    HStorage *storage = hilen_text_storage(length);
    if (!storage) return (Text){};
    storage->bytes[length] = 0;
    return (Text){.bytes = storage->bytes, .size = length, .owner = storage};
}

HILEN_CALL Text Text_with_length(int64_t length) {
    Text text = Text_try_with_length(length);
    if (!text.bytes) hilen_stop("out of memory");
    return text;
}

HILEN_CALL Text Text_new(const char *bytes, int64_t length) {
    Text text = Text_with_length(length);
    if (length > 0) {
        memcpy((char *)text.view.bytes, bytes, (size_t)length);
    }
    return text;
}

HILEN_CALL Text Text_of_c(const char *bytes) {
    if (bytes == nullptr) {
        return (Text){0};
    }
    return Text_new(bytes, (int64_t)strlen(bytes));
}

HILEN_CALL Text Text_clone(TextView text) {
    if (text.bytes == nullptr) {
        return (Text){};
    }
    hilen_clones++;
    return Text_new(text.bytes, text.length);
}

HILEN_CALL void Text_drop(Text text) {
    if (text.owner && !--text.owner->refs) {
        free(text.owner);
        hilen_live--;
    }
}

HILEN_CALL const char *hilen_terminated(TextView text, Text *held) {
    if (text.bytes == nullptr || text.bytes[text.length] == 0) {
        return text.bytes;
    }
    *held = Text_new(text.bytes, text.length);
    return held->view.bytes;
}

HILEN_CALL bool Text_eq(TextView first, TextView second) {
    return first.length == second.length &&
           memcmp(first.bytes, second.bytes, (size_t)first.length) == 0;
}

HILEN_CALL int Text_compare(TextView first, TextView second) {
    int64_t shared = first.length < second.length ? first.length : second.length;
    int found = shared ? memcmp(first.bytes, second.bytes, (size_t)shared) : 0;
    if (found != 0) {
        return found;
    }
    return (int)(first.length > second.length) - (int)(first.length < second.length);
}

HILEN_CALL bool Text_lt(TextView first, TextView second) {
    return Text_compare(first, second) < 0;
}

HILEN_CALL int64_t Text_utf16_length(TextView text) {
    int64_t units = 0;
    for (int64_t i = 0; i < text.length; i++) {
        uint8_t c = text.bytes[i];
        if ((c & 192) != 128) units += c >= 240 ? 2 : 1;
    }
    return units;
}

HILEN_CALL int64_t Text_count(TextView text) {
    int64_t letters = 0;
    for (int64_t at = 0; at < text.length; at++) {
        letters += ((unsigned char)text.bytes[at] & 0xC0) != 0x80;
    }
    return letters;
}

HILEN_CALL bool Text_is_empty(TextView text) {
    return text.length == 0;
}

HILEN_CALL void Text_add_assign_bytes(Text *text, const char *bytes, int64_t added) {
    if (!added) return;
    if (added < 0 || text->size > INT64_MAX - added) hilen_stop("text too large");
    uint64_t length = text->size + added;
    HStorage *storage = text->owner;
    if (!storage || storage->refs > 1 || text->bytes != storage->bytes || length > storage->capacity) {
        uint64_t capacity = length > (SIZE_MAX - sizeof(HStorage) - 1) / 2 ? length : length * 2;
        storage = hilen_text_storage(capacity < 32 ? 32 : capacity);
        if (!storage) hilen_stop("out of memory");
        if (text->size) memcpy(storage->bytes, text->bytes, text->size);
    }
    memmove(storage->bytes + text->size, bytes, added);
    storage->bytes[length] = 0;
    if (storage != text->owner) Text_drop(*text);
    *text = (Text){.bytes = storage->bytes, .size = length, .owner = storage};
}

HILEN_CALL void Text_add_assign(Text *text, TextView piece) {
    Text_add_assign_bytes(text, piece.bytes, piece.length);
}

HILEN_CALL bool Text_eq_bytes(TextView text, const char *bytes, int64_t length) {
    return text.length == length && memcmp(text.bytes, bytes, (size_t)length) == 0;
}

HILEN_CALL Text Text_add(TextView first, TextView second) {
    if (first.length > INT64_MAX - second.length) hilen_stop("text too large");
    Text text = Text_with_length(first.length + second.length);
    if (text.view.length > 0) {
        char *into = (char *)text.view.bytes;
        if (first.length) memcpy(into, first.bytes, (size_t)first.length);
        if (second.length) memcpy(into + first.length, second.bytes, (size_t)second.length);
    }
    return text;
}

static int hilen_digits(const char **at) {
    const char *start = *at;
    while (**at >= '0' && **at <= '9') {
        (*at)++;
    }
    return *at > start;
}

static bool hilen_number_syntax(const char *start) {
    const char *at = start;
    if (*at == '+' || *at == '-') {
        at++;
    }
    if (strcmp(at, "inf") != 0 && strcmp(at, "nan") != 0) {
        if (!hilen_digits(&at)) {
            return false;
        }
        if (*at == '.') {
            at++;
            if (!hilen_digits(&at)) {
                return false;
            }
        }
        if (*at == 'e' || *at == 'E') {
            at++;
            if (*at == '+' || *at == '-') {
                at++;
            }
            if (!hilen_digits(&at)) {
                return false;
            }
        }
        if (*at != 0) {
            return false;
        }
    }
    return true;
}

HILEN_CALL Option_F64 Text_number(TextView text) {
    if (memchr(text.bytes, 0, (size_t)text.length) != nullptr) {
        return (Option_F64){.tag = OPTION_NONE};
    }
    Text held = {};
    const char *start = hilen_terminated(text, &held);
    Option_F64 number = {.tag = OPTION_NONE};
    if (hilen_number_syntax(start)) {
        number = (Option_F64){.tag = OPTION_SOME, .as.Some.value_0 = strtod(start, nullptr)};
    }
    Text_drop(held);
    return number;
}

HILEN_CALL bool Text_number_f32(TextView text, float *out) {
    if (memchr(text.bytes, 0, (size_t)text.length) != nullptr) {
        return false;
    }
    Text held = {};
    const char *start = hilen_terminated(text, &held);
    bool valid = hilen_number_syntax(start);
    if (valid) {
        *out = strtof(start, nullptr);
        const char *digits = start + (*start == '+' || *start == '-');
        valid = !isinf(*out) || strcmp(digits, "inf") == 0;
    }
    Text_drop(held);
    return valid;
}

HILEN_CALL bool Text_number_integer(TextView text, int bits, bool signed_type, unsigned __int128 *out) {
    if (!text.length) {
        return false;
    }
    bool negative = text.bytes[0] == '-';
    int64_t first = negative || text.bytes[0] == '+';
    if (first == text.length || (negative && !signed_type)) {
        return false;
    }
    unsigned __int128 limit = ~(unsigned __int128)0;
    if (signed_type) {
        limit = ((unsigned __int128)1 << (bits - 1)) - !negative;
    } else if (bits < 128) {
        limit = ((unsigned __int128)1 << bits) - 1;
    }
    unsigned __int128 value = 0;
    for (int64_t at = first; at < text.length; ++at) {
        unsigned digit = (unsigned char)text.bytes[at] - '0';
        if (digit > 9 || value > (limit - digit) / 10) {
            return false;
        }
        value = value * 10 + digit;
    }
    *out = negative ? -value : value;
    return true;
}

static const hilen_type hilen_texts_type = {
    .size = sizeof(Text),
    .slot = sizeof(Text),
    .clone = Text_clone_callback,
    .release = Text_drop_callback,
};

HILEN_CALL Array hilen_texts_new() {
    return Array_new(0, &hilen_texts_type);
}

HILEN_CALL void hilen_texts_add(Array *list, const char *bytes, int64_t length) {
    Text text = Text_new(bytes, length);
    Array_append(list, &hilen_texts_type, &text);
}

static void hilen_piece_add(Array *list, const char *bytes, int64_t length, bool views) {
    if (!views) {
        hilen_texts_add(list, bytes, length);
        return;
    }
    Text piece = {.view = {bytes, length}};
    Array_append(list, &hilen_texts_type, &piece);
}

static int hilen_blank(char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}

// Subtract pointers only within a span that fits ptrdiff_t on 32-bit targets.
static int64_t hilen_find_byte(TextView text, char key, int64_t start, int64_t limit) {
    while (start < limit) {
        int64_t size = limit - start;
        if (size > INT32_MAX) size = INT32_MAX;
        const char *base = text.bytes + start;
        const char *hit = memchr(base, key, (size_t)size);
        if (hit) return start + (hit - base);
        start += size;
    }
    return limit;
}

HILEN_CALL bool Text_next_line(TextView text, int64_t *at, TextView *piece) {
    int64_t start = *at;
    if (start >= text.length) return false;
    int64_t end = hilen_find_byte(text, '\n', start, text.length);
    *at = end < text.length ? end + 1 : end;
    if (end > start && text.bytes[end - 1] == '\r') end--;
    *piece = (TextView){text.bytes + start, end - start};
    return true;
}

static Array hilen_lines(TextView text, bool views) {
    Array lines = hilen_texts_new();
    TextView piece = {0};
    int64_t at = 0;
    while (Text_next_line(text, &at, &piece)) {
        hilen_piece_add(&lines, piece.bytes, piece.length, views);
    }
    return lines;
}

HILEN_CALL Array Text_lines(TextView text) {
    return hilen_lines(text, false);
}

HILEN_CALL Array Text_lines_views(TextView text) {
    return hilen_lines(text, true);
}

HILEN_CALL bool Text_next_word(TextView text, int64_t *at, TextView *piece) {
    int64_t start = *at;
    while (start < text.length && hilen_blank(text.bytes[start])) start++;
    if (start == text.length) return false;
    int64_t end = start + 1;
    while (end < text.length && !hilen_blank(text.bytes[end])) end++;
    *at = end;
    *piece = (TextView){text.bytes + start, end - start};
    return true;
}

static Array hilen_words(TextView text, bool views) {
    Array words = hilen_texts_new();
    TextView piece = {0};
    int64_t at = 0;
    while (Text_next_word(text, &at, &piece)) {
        hilen_piece_add(&words, piece.bytes, piece.length, views);
    }
    return words;
}

HILEN_CALL Array Text_words(TextView text) {
    return hilen_words(text, false);
}

HILEN_CALL Array Text_words_views(TextView text) {
    return hilen_words(text, true);
}

static int64_t hilen_match(TextView text, TextView pattern, int64_t start) {
    int64_t last = text.length - pattern.length;
    while (start <= last) {
        int64_t match = hilen_find_byte(text, pattern.bytes[0], start, last + 1);
        if (match > last) return -1;
        if (pattern.length == 1 || !memcmp(text.bytes + match + 1, pattern.bytes + 1, pattern.length - 1))
            return match;
        start = match + 1;
    }
    return -1;
}

HILEN_CALL bool Text_next_part(TextView text, TextView separator, int64_t *at, TextView *piece) {
    int64_t start = *at;
    if (start < 0) return false;
    int64_t end = 0;
    if (!separator.length) {
        if (start == text.length) return false;
        end = start + 1;
        while (end < text.length && ((unsigned char)text.bytes[end] & 0xC0) == 0x80) end++;
        *at = end;
    } else {
        end = hilen_match(text, separator, start);
        if (end < 0) {
            end = text.length;
            *at = -1;
        } else {
            *at = end + separator.length;
        }
    }
    *piece = (TextView){start ? text.bytes + start : text.bytes, end - start};
    return true;
}

static Array hilen_split(TextView text, TextView separator, bool views) {
    Array pieces = hilen_texts_new();
    TextView piece = {0};
    int64_t at = 0;
    while (Text_next_part(text, separator, &at, &piece)) {
        hilen_piece_add(&pieces, piece.bytes, piece.length, views);
    }
    return pieces;
}

HILEN_CALL Array Text_split(TextView text, TextView separator) {
    return hilen_split(text, separator, false);
}

HILEN_CALL Array Text_split_views(TextView text, TextView separator) {
    return hilen_split(text, separator, true);
}

HILEN_CALL TextView Text_trim_view(TextView text) {
    int64_t start = 0;
    int64_t end = text.length;
    while (start < end && hilen_blank(text.bytes[start])) {
        start++;
    }
    while (end > start && hilen_blank(text.bytes[end - 1])) {
        end--;
    }
    return (TextView){text.bytes + start, end - start};
}

HILEN_CALL Text Text_trim(TextView text) {
    TextView trimmed = Text_trim_view(text);
    return Text_new(trimmed.bytes, trimmed.length);
}

HILEN_CALL bool Text_contains(TextView text, TextView part) {
    return !part.length || hilen_match(text, part, 0) >= 0;
}

HILEN_CALL bool Text_starts_with(TextView text, TextView part) {
    if (!part.length) return true;
    return part.length <= text.length &&
           memcmp(text.bytes, part.bytes, (size_t)part.length) == 0;
}

HILEN_CALL bool Text_ends_with(TextView text, TextView part) {
    if (!part.length) return true;
    int64_t from = text.length - part.length;
    return from >= 0 && memcmp(text.bytes + from, part.bytes, (size_t)part.length) == 0;
}

HILEN_CALL int64_t Text_size(TextView text) {
    return text.length;
}

HILEN_CALL int64_t Text_byte(TextView text, int64_t at) {
    return Text_byte_at(text, at, nullptr, 0);
}

static int hilen_inside_letter(TextView text, int64_t at) {
    return at < text.length && ((unsigned char)text.bytes[at] & 0xC0) == 0x80;
}

HILEN_CALL Option_I64 Text_index_of(TextView text, TextView part, int64_t start) {
    if (start < 0 || start > text.length || hilen_inside_letter(text, start))
        return (Option_I64){.tag = OPTION_NONE};
    int64_t at = part.length ? hilen_match(text, part, start) : start;
    if (at < 0) return (Option_I64){.tag = OPTION_NONE};
    return (Option_I64){.tag = OPTION_SOME, .as.Some.value_0 = at};
}

HILEN_CALL Option_I64 Text_last_index_of(TextView text, TextView part, int64_t start) {
    if (start < 0 || start > text.length || hilen_inside_letter(text, start))
        return (Option_I64){.tag = OPTION_NONE};
    if (!part.length) return (Option_I64){.tag = OPTION_SOME, .as.Some.value_0 = start};
    int64_t last = text.length - part.length;
    for (int64_t at = start < last ? start : last; at >= 0; at--) {
        if (text.bytes[at] == part.bytes[0] && !memcmp(text.bytes + at, part.bytes, (size_t)part.length))
            return (Option_I64){.tag = OPTION_SOME, .as.Some.value_0 = at};
    }
    return (Option_I64){.tag = OPTION_NONE};
}

HILEN_CALL TextView Text_range(TextView text, int64_t from, int64_t to, const char *file, int line) {
    if (to < from) return (TextView){text.bytes, 0};
    if (from < 0 || to >= text.length) {
        h_stop(file, line, "the part %d to %d is out of range of a text of %d bytes", "", from, to, text.length);
    }
    if (hilen_inside_letter(text, from) || hilen_inside_letter(text, to + 1)) {
        h_stop(file, line, "the part %d to %d of a text cuts a letter", "", from, to, 0);
    }
    return (TextView){text.bytes + from, to - from + 1};
}

HILEN_CALL TextView Text_part_view(TextView text, int64_t from, int64_t to) {
    return Text_range(text, from, to, nullptr, 0);
}

HILEN_CALL Text Text_part(TextView text, int64_t from, int64_t to) {
    TextView part = Text_part_view(text, from, to);
    return Text_new(part.bytes, part.length);
}

static int64_t encode_letter(int64_t code, char bytes[4]) {
    if (code < 0 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
        char message[96] = {};
        snprintf(message, sizeof message, "%lld is the number of no letter", (long long)code);
        hilen_stop(message);
    }
    uint32_t number = (uint32_t)code;
    int64_t length = 0;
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
    return length;
}

HILEN_CALL Text hilen_letter(int64_t code) {
    char bytes[4] = {};
    return Text_new(bytes, encode_letter(code, bytes));
}

static uint64_t hilen_mix(uint64_t hash, uint64_t bits) {
    hash ^= bits + 0x9e3779b97f4a7c15u + (hash << 6) + (hash >> 2);
    hash ^= hash >> 31;
    hash *= 0xbf58476d1ce4e5b9u;
    hash ^= hash >> 29;
    return hash;
}

HILEN_CALL uint64_t hilen_hash_text(uint64_t hash, TextView text) {
    uint64_t letters = 0xcbf29ce484222325u;
    for (int64_t at = 0; at < text.length; at++) {
        letters ^= (unsigned char)text.bytes[at];
        letters *= 0x100000001b3u;
    }
    return hilen_mix(hash, letters);
}

HILEN_CALL uint64_t Text_hash(TextView text) {
    return hilen_hash_text(HILEN_HASH_START, text);
}

enum : uint8_t { LETTER = 1, DIGIT = 2, SPACE = 4, CASED = 8, IGNORABLE = 16, NUMBER = 32 };

static uint32_t next_letter(TextView text, int64_t *at) {
    uint8_t first = text.bytes[(*at)++];
    if (first < 128) return first;
    int count = first < 224 ? 1 : first < 240 ? 2 : 3;
    uint32_t code = first & (63 >> count);
    while (count-- > 0) {
        if (*at >= text.length || (text.bytes[*at] & 192) != 128) return 0xfffd;
        code = (code << 6) | (text.bytes[(*at)++] & 63);
    }
    return code;
}

static UnicodeRange properties(uint32_t code) {
    size_t lo = 0, hi = sizeof unicode_ranges / sizeof *unicode_ranges;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        UnicodeRange r = unicode_ranges[mid];
        if (code < r.first) hi = mid;
        else if (code > r.last) lo = mid + 1;
        else return r;
    }
    return (UnicodeRange){};
}

static bool all_match(TextView text, uint8_t flags) {
    for (int64_t at = 0; at < text.length;) {
        if (!(properties(next_letter(text, &at)).flags & flags)) return false;
    }
    return text.length != 0;
}

HILEN_CALL bool Text_is_letter(TextView text) { return all_match(text, LETTER); }
HILEN_CALL bool Text_is_digit(TextView text) { return all_match(text, DIGIT); }
HILEN_CALL bool Text_is_alphanumeric(TextView text) { return all_match(text, LETTER | NUMBER); }
HILEN_CALL bool Text_is_whitespace(TextView text) { return all_match(text, SPACE); }

HILEN_CALL Array Text_characters(TextView text) {
    Array result = hilen_texts_new();
    for (int64_t at = 0; at < text.length;) {
        int64_t start = at;
        next_letter(text, &at);
        hilen_texts_add(&result, text.bytes + start, at - start);
    }
    return result;
}

static bool followed_by_cased(TextView text, int64_t at) {
    while (at < text.length) {
        uint8_t flags = properties(next_letter(text, &at)).flags;
        if (!(flags & IGNORABLE)) return flags & CASED;
    }
    return false;
}

static Text change_case(TextView text, bool upper) {
    int64_t ascii = 0;
    while (ascii < text.length && (unsigned char)text.bytes[ascii] < 128) ascii++;
    if (ascii == text.length) {
        Text result = Text_with_length(text.length);
        char *out = (char *)result.bytes;
        unsigned char first = upper ? 'a' : 'A';
        for (int64_t i = 0; i < text.length; i++) {
            unsigned char c = text.bytes[i];
            out[i] = (unsigned)(c - first) < 26 ? c ^ 32 : c;
        }
        return result;
    }
    Text result = Text_new("", 0);
    bool cased = false;
    for (int64_t at = 0; at < text.length;) {
        uint32_t code = next_letter(text, &at);
        UnicodeRange r = properties(code);
        int32_t delta = upper ? r.upper : r.lower;
        if (!upper && code == 0x3a3 && cased && !followed_by_cased(text, at)) delta = 31;
        if (!(r.flags & IGNORABLE)) cased = r.flags & CASED;
        char bytes[4] = {};
        if (delta >= 0x110000) {
            const uint32_t *letters = expansions[delta - 0x110000];
            for (int i = 0; i < 3 && letters[i]; i++) {
                Text_add_assign_bytes(&result, bytes, encode_letter(letters[i], bytes));
            }
        } else {
            Text_add_assign_bytes(&result, bytes, encode_letter(code + delta, bytes));
        }
    }
    return result;
}

HILEN_CALL Text Text_lowercase(TextView text) { return change_case(text, false); }
HILEN_CALL Text Text_uppercase(TextView text) { return change_case(text, true); }

HILEN_CALL Text Text_replace(TextView text, TextView pattern, TextView replacement) {
    return Text_replace_limited(text, pattern, replacement, INT64_MAX, nullptr, 0);
}

HILEN_CALL Text Text_replace_limited(TextView text, TextView pattern, TextView replacement,
                                     int64_t count, const char *file, int line) {
    if (count < 0) h_stop(file, line, "`replace` takes a count from 0 on, not %d", "", count, 0, 0);
    if (!pattern.length || !count) return Text_clone(text);
    Text result = Text_new("", 0);
    int64_t start = 0;
    int64_t at = 0;
    while (count > 0 && (at = hilen_match(text, pattern, start)) >= 0) {
        Text_add_assign_bytes(&result, text.bytes + start, at - start);
        Text_add_assign(&result, replacement);
        start = at + pattern.length;
        count--;
    }
    Text_add_assign_bytes(&result, text.bytes + start, text.length - start);
    return result;
}

HILEN_CALL Text Text_repeat(TextView text, int64_t count, const char *file, int line) {
    if (count < 0) h_stop(file, line, "`repeat` takes a count from 0 on, not %d", "", count, 0, 0);
    if (!text.length || !count) return Text_with_length(0);
    if (count > INT64_MAX / text.length) h_stop(file, line, "text too large", "", 0, 0, 0);
    Text result = Text_with_length(text.length * count);
    char *bytes = result.owner->bytes;
    memcpy(bytes, text.bytes, (size_t)text.length);
    int64_t used = text.length;
    while (used < result.size) {
        int64_t left = result.size - used;
        int64_t size = used < left ? used : left;
        memcpy(bytes + used, bytes, (size_t)size);
        used += size;
    }
    return result;
}

HILEN_CALL Text Text_from_bytes_lossy(const Array *bytes) {
    const uint8_t *data = bytes->data;
    Text output = Text_new("", 0);
    int64_t start = 0;
    for (int64_t at = 0; at < bytes->count;) {
        int64_t lead = at;
        uint8_t first = data[at++];
        if (first < 0x80) continue;
        if (first >= 0xc2 && first <= 0xf4) {
            int remaining = first < 0xe0 ? 1 : first < 0xf0 ? 2 : 3;
            uint8_t low = first == 0xe0 ? 0xa0 : first == 0xf0 ? 0x90 : 0x80;
            uint8_t high = first == 0xed ? 0x9f : first == 0xf4 ? 0x8f : 0xbf;
            while (remaining && at < bytes->count && data[at] >= low && data[at] <= high) {
                at++;
                remaining--;
                low = 0x80;
                high = 0xbf;
            }
            if (!remaining) continue;
        }
        Text_add_assign_bytes(&output, (const char *)data + start, lead - start);
        Text_add_assign_bytes(&output, "\xef\xbf\xbd", 3);
        start = at;
    }
    if (start < bytes->count)
        Text_add_assign_bytes(&output, (const char *)data + start, bytes->count - start);
    return output;
}
