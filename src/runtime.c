/* The POSIX calls of the file functions, like stat and opendir, which plain
   C11 does not declare. */
#define _POSIX_C_SOURCE 200809L

#include <dirent.h>
#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

/* How many lists and texts are not freed yet. With the variable MATH_LISTS
   set, a program tells it when it ends, so a test can see that every one
   was freed. */
static int64_t math_rt_live = 0;

static void math_rt_tell_live(void) {
    fprintf(stderr, "lists left: %lld\n", (long long)math_rt_live);
}

__attribute__((constructor)) static void math_rt_watch(void) {
    if (getenv("MATH_LISTS") != NULL) {
        atexit(math_rt_tell_live);
    }
}

static void math_rt_stop(const char *message) {
    fflush(stdout);
    fprintf(stderr, "error: %s\n", message);
    exit(1);
}

static void *math_rt_alloc(size_t bytes) {
    void *memory = malloc(bytes > 0 ? bytes : 1);
    if (memory == NULL) {
        math_rt_stop("out of memory");
    }
    return memory;
}

/* Bytes that grow at their end. */
typedef struct {
    char *bytes;
    size_t length;
    size_t capacity;
} math_rt_bytes;

static void math_rt_add_bytes(math_rt_bytes *to, const char *bytes, size_t length) {
    if (to->length + length > to->capacity) {
        size_t capacity = to->capacity < 64 ? 64 : to->capacity;
        while (capacity < to->length + length) {
            capacity *= 2;
        }
        char *grown = realloc(to->bytes, capacity);
        if (grown == NULL) {
            math_rt_stop("out of memory");
        }
        to->bytes = grown;
        to->capacity = capacity;
    }
    if (length > 0) {
        memcpy(to->bytes + to->length, bytes, length);
    }
    to->length += length;
}

/* Where every write goes: to stdout, or into the text that a text in
   quotes with values in braces is made into. The values in braces are
   computed before the first write, so 1 text is made at a time. */
static math_rt_bytes math_rt_sink = {NULL, 0, 0};
static int math_rt_sinking = 0;

static void math_rt_emit(const char *bytes, size_t length) {
    if (math_rt_sinking) {
        math_rt_add_bytes(&math_rt_sink, bytes, length);
    } else {
        fwrite(bytes, 1, length, stdout);
    }
}

void math_rt_write_text(const char *text) {
    math_rt_emit(text, strlen(text));
}

void math_rt_write_real(double value) {
    if (isnan(value)) {
        math_rt_write_text("nan");
        return;
    }
    if (isinf(value)) {
        math_rt_write_text(value > 0 ? "inf" : "-inf");
        return;
    }
    /* A zero can carry a minus, like the result of -1 * 0. In math a zero
       has no sign, so it prints as 0. */
    if (value == 0) {
        math_rt_write_text("0");
        return;
    }
    /* 17 digits always read back as the same double. Fewer are tried first,
       so 0.1 prints as 0.1 and not as 0.10000000000000001. */
    char text[64];
    int digits = 1;
    for (; digits < 17; digits++) {
        snprintf(text, sizeof text, "%.*e", digits - 1, value);
        if (strtod(text, NULL) == value) {
            break;
        }
    }
    snprintf(text, sizeof text, "%.*e", digits - 1, value);
    int exponent = atoi(strchr(text, 'e') + 1);
    /* Plain %g would print 100 as 1e+02, so the exponent form is kept for
       very big and very small numbers only. */
    if (exponent >= -5 && exponent < 17) {
        int decimals = digits - 1 - exponent;
        snprintf(text, sizeof text, "%.*f", decimals > 0 ? decimals : 0, value);
    }
    math_rt_write_text(text);
}

void math_rt_print_real(double value) {
    math_rt_write_real(value);
    math_rt_emit("\n", 1);
}

/* Texts. A value of Math holds the address of a Text. A text never
   changes, so 2 values share one with no copy. It counts the values that
   use it and is freed at a count of 0. The bytes are UTF-8 with a 0 byte
   behind them, so a C call can take them as a path. */

typedef struct {
    int64_t refs;
    int64_t length;
    char bytes[];
} math_rt_text;

static math_rt_text *math_rt_text_make(int64_t length) {
    math_rt_text *text = math_rt_alloc(sizeof(math_rt_text) + (size_t)length + 1);
    text->refs = 1;
    text->length = length;
    text->bytes[length] = 0;
    math_rt_live++;
    return text;
}

math_rt_text *math_rt_text_new(const char *bytes, int64_t length) {
    math_rt_text *text = math_rt_text_make(length);
    if (length > 0) {
        memcpy(text->bytes, bytes, (size_t)length);
    }
    return text;
}

void math_rt_text_retain(math_rt_text *text) {
    if (text != NULL) {
        text->refs++;
    }
}

void math_rt_text_release(math_rt_text *text) {
    if (text == NULL || --text->refs > 0) {
        return;
    }
    free(text);
    math_rt_live--;
}

/* A real of Math that holds an address, and the address it holds. */
static double math_rt_real_of(const void *address) {
    double real;
    memcpy(&real, &address, sizeof real);
    return real;
}

static math_rt_text *math_rt_text_in(const double *real) {
    math_rt_text *text;
    memcpy(&text, real, sizeof text);
    return text;
}

void math_rt_begin(void) {
    if (math_rt_sinking) {
        math_rt_stop("a text is made while another one is");
    }
    math_rt_sinking = 1;
    math_rt_sink.length = 0;
}

math_rt_text *math_rt_end(void) {
    math_rt_sinking = 0;
    return math_rt_text_new(math_rt_sink.bytes, (int64_t)math_rt_sink.length);
}

/* A text as it is, with no quotes. */
void math_rt_write_string(const math_rt_text *text) {
    math_rt_emit(text->bytes, (size_t)text->length);
}

/* A text in quotes, the way the source writes it. */
void math_rt_write_quoted(const math_rt_text *text) {
    math_rt_emit("\"", 1);
    int64_t start = 0;
    for (int64_t at = 0; at < text->length; at++) {
        const char *escape = NULL;
        switch (text->bytes[at]) {
        case '"':
            escape = "\\\"";
            break;
        case '\\':
            escape = "\\\\";
            break;
        case '\n':
            escape = "\\n";
            break;
        case '\t':
            escape = "\\t";
            break;
        case '{':
            escape = "\\{";
            break;
        default:
            continue;
        }
        math_rt_emit(text->bytes + start, (size_t)(at - start));
        math_rt_emit(escape, 2);
        start = at + 1;
    }
    math_rt_emit(text->bytes + start, (size_t)(text->length - start));
    math_rt_emit("\"", 1);
}

/* Arrays and dictionaries. A value of Math holds the address of a List.
   The List counts the values that use it, and a change of a List that 2
   values use copies it first, so each value acts as its own copy. The
   elements live in their own block, so the address of the List stays
   when the block grows. */

typedef void (*math_rt_each)(double *);
typedef uint64_t (*math_rt_key_hash)(const double *);
typedef int64_t (*math_rt_key_same)(const double *, const double *);

typedef struct {
    int64_t refs;
    /* The elements, or the keys of a dictionary. */
    int64_t count;
    /* The slots the data block has room for. */
    int64_t capacity;
    /* The reals of a key. 0 for an array. */
    int64_t key_width;
    /* The reals of an element, or of a value of a dictionary. */
    int64_t width;
    /* Count the lists and texts inside 1 element or value up or down.
       NULL when an element holds none. */
    math_rt_each retain;
    math_rt_each release;
    /* Count the texts inside 1 key up or down, and hash and compare 2 keys
       by their letters. NULL for a key that holds no text, whose bits say
       all. */
    math_rt_each key_retain;
    math_rt_each key_release;
    math_rt_key_hash key_hash;
    math_rt_key_same key_same;
    /* An array: count elements of width reals. A dictionary: capacity
       slots, each a state, then the key, then the value. */
    double *data;
} math_rt_list;

enum { SLOT_EMPTY = 0, SLOT_FULL = 1, SLOT_GONE = 2 };

static int64_t math_rt_slot_width(const math_rt_list *list) {
    return list->key_width > 0 ? 1 + list->key_width + list->width : list->width;
}

static math_rt_list *math_rt_make(int64_t key_width, int64_t width, int64_t capacity,
                                  math_rt_each retain, math_rt_each release) {
    math_rt_list *list = math_rt_alloc(sizeof(math_rt_list));
    list->refs = 1;
    math_rt_live++;
    list->count = 0;
    list->capacity = capacity;
    list->key_width = key_width;
    list->width = width;
    list->retain = retain;
    list->release = release;
    list->key_retain = NULL;
    list->key_release = NULL;
    list->key_hash = NULL;
    list->key_same = NULL;
    size_t reals = (size_t)(capacity * math_rt_slot_width(list));
    list->data = math_rt_alloc(reals * sizeof(double));
    if (key_width > 0) {
        memset(list->data, 0, reals * sizeof(double));
    }
    return list;
}

void math_rt_retain(math_rt_list *list) {
    if (list != NULL) {
        list->refs++;
    }
}

/* The key at slot `at` of a dictionary. */
static double *math_rt_key_at(const math_rt_list *list, int64_t at) {
    return list->data + at * math_rt_slot_width(list) + 1;
}

/* The element or the value at slot `at`, an index of an array or a slot of
   a dictionary. */
static double *math_rt_value_at(const math_rt_list *list, int64_t at) {
    double *slot = list->data + at * math_rt_slot_width(list);
    return list->key_width > 0 ? slot + 1 + list->key_width : slot;
}

static int math_rt_used(const math_rt_list *list, int64_t at) {
    return list->key_width == 0 || list->data[at * math_rt_slot_width(list)] == SLOT_FULL;
}

static int64_t math_rt_slots(const math_rt_list *list) {
    return list->key_width > 0 ? list->capacity : list->count;
}

void math_rt_release(math_rt_list *list) {
    if (list == NULL || --list->refs > 0) {
        return;
    }
    for (int64_t at = 0; at < math_rt_slots(list); at++) {
        if (!math_rt_used(list, at)) {
            continue;
        }
        if (list->release != NULL) {
            list->release(math_rt_value_at(list, at));
        }
        if (list->key_release != NULL) {
            list->key_release(math_rt_key_at(list, at));
        }
    }
    free(list->data);
    free(list);
    math_rt_live--;
}

/* The list itself when only 1 value uses it, else a copy of it for the
   value that is about to change it. */
math_rt_list *math_rt_unique(math_rt_list *list) {
    if (list->refs == 1) {
        return list;
    }
    math_rt_list *copy = math_rt_make(list->key_width, list->width, list->capacity,
                                      list->retain, list->release);
    copy->key_retain = list->key_retain;
    copy->key_release = list->key_release;
    copy->key_hash = list->key_hash;
    copy->key_same = list->key_same;
    copy->count = list->count;
    size_t reals = (size_t)(math_rt_slots(list) * math_rt_slot_width(list));
    memcpy(copy->data, list->data, reals * sizeof(double));
    for (int64_t at = 0; at < math_rt_slots(copy); at++) {
        if (!math_rt_used(copy, at)) {
            continue;
        }
        if (copy->retain != NULL) {
            copy->retain(math_rt_value_at(copy, at));
        }
        if (copy->key_retain != NULL) {
            copy->key_retain(math_rt_key_at(copy, at));
        }
    }
    list->refs--;
    return copy;
}

double math_rt_count(const math_rt_list *list) {
    return (double)list->count;
}

/* A new array of `count` elements, which the caller fills. */
math_rt_list *math_rt_array_new(int64_t width, int64_t count, math_rt_each retain,
                                math_rt_each release) {
    math_rt_list *list = math_rt_make(0, width, count, retain, release);
    list->count = count;
    return list;
}

double *math_rt_data(const math_rt_list *list) {
    return list->data;
}

/* The element at an index, which has to be a whole number in the array. */
double *math_rt_at(const math_rt_list *list, double index) {
    char message[96];
    if (index != floor(index)) {
        snprintf(message, sizeof message, "the index %g of an array is no whole number", index);
        math_rt_stop(message);
    }
    if (index < 0 || index >= (double)list->count) {
        snprintf(message, sizeof message,
                 "the index %g is out of range of an array of %lld elements", index,
                 (long long)list->count);
        math_rt_stop(message);
    }
    return list->data + (int64_t)index * list->width;
}

/* A new last element of an array that only 1 value uses, which the
   caller fills. */
double *math_rt_push(math_rt_list *list) {
    if (list->count == list->capacity) {
        list->capacity = list->capacity < 4 ? 4 : list->capacity * 2;
        size_t bytes = (size_t)(list->capacity * list->width) * sizeof(double);
        double *data = realloc(list->data, bytes > 0 ? bytes : 1);
        if (data == NULL) {
            math_rt_stop("out of memory");
        }
        list->data = data;
    }
    list->count++;
    return list->data + (list->count - 1) * list->width;
}

/* A new array with the elements of `first`, then those of `second`. */
math_rt_list *math_rt_join(const math_rt_list *first, const math_rt_list *second) {
    int64_t width = first->width;
    math_rt_list *list = math_rt_array_new(width, first->count + second->count, first->retain,
                                           first->release);
    size_t left = (size_t)(first->count * width);
    memcpy(list->data, first->data, left * sizeof(double));
    memcpy(list->data + left, second->data, (size_t)(second->count * width) * sizeof(double));
    if (list->retain != NULL) {
        for (int64_t at = 0; at < list->count; at++) {
            list->retain(list->data + at * width);
        }
    }
    return list;
}

/* A key in the form it is kept and compared in: a zero with no sign, and
   1 form of not a number. So 2 keys are the same when their bits are. */
static double math_rt_plain(double real) {
    if (real == 0) {
        return 0.0;
    }
    if (isnan(real)) {
        return NAN;
    }
    return real;
}

static uint64_t math_rt_mix(uint64_t hash, uint64_t bits) {
    hash ^= bits + 0x9e3779b97f4a7c15u + (hash << 6) + (hash >> 2);
    hash ^= hash >> 31;
    hash *= 0xbf58476d1ce4e5b9u;
    hash ^= hash >> 29;
    return hash;
}

/* The hash of a key goes from real to real. These 2 take the next real,
   or the next text, into it. The code of Math calls them for a key that
   holds a text. */
uint64_t math_rt_mix_real(uint64_t hash, double real) {
    real = math_rt_plain(real);
    uint64_t bits;
    memcpy(&bits, &real, sizeof bits);
    return math_rt_mix(hash, bits);
}

uint64_t math_rt_mix_text(uint64_t hash, const math_rt_text *text) {
    uint64_t letters = 0xcbf29ce484222325u;
    for (int64_t at = 0; at < text->length; at++) {
        letters ^= (unsigned char)text->bytes[at];
        letters *= 0x100000001b3u;
    }
    return math_rt_mix(hash, letters);
}

int64_t math_rt_same_real(double first, double second) {
    first = math_rt_plain(first);
    second = math_rt_plain(second);
    return memcmp(&first, &second, sizeof first) == 0;
}

int64_t math_rt_same_text(const math_rt_text *first, const math_rt_text *second) {
    return first == second || (first->length == second->length &&
                                memcmp(first->bytes, second->bytes, (size_t)first->length) == 0);
}

static uint64_t math_rt_hash(const math_rt_list *list, const double *key) {
    if (list->key_hash != NULL) {
        return list->key_hash(key);
    }
    uint64_t hash = 0x9e3779b97f4a7c15u;
    for (int64_t at = 0; at < list->key_width; at++) {
        hash = math_rt_mix_real(hash, key[at]);
    }
    return hash;
}

static int math_rt_same_key(const math_rt_list *list, const double *slot, const double *key) {
    if (list->key_same != NULL) {
        return list->key_same(slot + 1, key) != 0;
    }
    for (int64_t at = 0; at < list->key_width; at++) {
        double real = math_rt_plain(key[at]);
        if (memcmp(&slot[1 + at], &real, sizeof real) != 0) {
            return 0;
        }
    }
    return 1;
}

/* The slot of a key, or -1 when the dictionary does not have it. */
static int64_t math_rt_find_slot(const math_rt_list *list, const double *key) {
    if (list->capacity == 0) {
        return -1;
    }
    int64_t width = math_rt_slot_width(list);
    int64_t at = (int64_t)(math_rt_hash(list, key) % (uint64_t)list->capacity);
    for (int64_t step = 0; step < list->capacity; step++) {
        double *slot = list->data + at * width;
        if (slot[0] == SLOT_EMPTY) {
            return -1;
        }
        if (slot[0] == SLOT_FULL && math_rt_same_key(list, slot, key)) {
            return at;
        }
        at = (at + 1) % list->capacity;
    }
    return -1;
}

math_rt_list *math_rt_dict_new(int64_t key_width, int64_t width, int64_t count,
                               math_rt_each retain, math_rt_each release,
                               math_rt_each key_retain, math_rt_each key_release,
                               math_rt_key_hash key_hash, math_rt_key_same key_same) {
    int64_t capacity = 8;
    while (capacity < count * 2) {
        capacity *= 2;
    }
    math_rt_list *list = math_rt_make(key_width, width, capacity, retain, release);
    list->key_retain = key_retain;
    list->key_release = key_release;
    list->key_hash = key_hash;
    list->key_same = key_same;
    return list;
}

/* Puts the slots of a dictionary into a block twice as big. */
static void math_rt_grow(math_rt_list *list) {
    int64_t width = math_rt_slot_width(list);
    double *old = list->data;
    int64_t old_capacity = list->capacity;
    list->capacity *= 2;
    list->data = math_rt_alloc((size_t)(list->capacity * width) * sizeof(double));
    memset(list->data, 0, (size_t)(list->capacity * width) * sizeof(double));
    for (int64_t slot = 0; slot < old_capacity; slot++) {
        double *from = old + slot * width;
        if (from[0] != SLOT_FULL) {
            continue;
        }
        int64_t at = (int64_t)(math_rt_hash(list, from + 1) % (uint64_t)list->capacity);
        while (list->data[at * width] == SLOT_FULL) {
            at = (at + 1) % list->capacity;
        }
        memcpy(list->data + at * width, from, (size_t)width * sizeof(double));
    }
    free(old);
}

/* The value of a key of a dictionary that only 1 value uses. A key it
   does not have yet is added, with a value of zeros, which holds no list
   and no text. The key stays the caller's, the dictionary keeps a copy. */
double *math_rt_dict_slot(math_rt_list *list, const double *key) {
    int64_t found = math_rt_find_slot(list, key);
    if (found >= 0) {
        return math_rt_value_at(list, found);
    }
    int64_t width = math_rt_slot_width(list);
    int64_t taken = 0;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        taken += list->data[slot * width] != SLOT_EMPTY;
    }
    if ((taken + 1) * 2 > list->capacity) {
        math_rt_grow(list);
    }
    int64_t at = (int64_t)(math_rt_hash(list, key) % (uint64_t)list->capacity);
    while (list->data[at * width] == SLOT_FULL) {
        at = (at + 1) % list->capacity;
    }
    double *slot = list->data + at * width;
    slot[0] = SLOT_FULL;
    for (int64_t real = 0; real < list->key_width; real++) {
        slot[1 + real] = math_rt_plain(key[real]);
    }
    if (list->key_retain != NULL) {
        list->key_retain(slot + 1);
    }
    memset(slot + 1 + list->key_width, 0, (size_t)list->width * sizeof(double));
    list->count++;
    return slot + 1 + list->key_width;
}

/* Gives a key of a dictionary that only 1 value uses the value at
   `value`, which it takes over. */
void math_rt_dict_put(math_rt_list *list, const double *key, const double *value) {
    double *slot = math_rt_dict_slot(list, key);
    if (list->release != NULL) {
        list->release(slot);
    }
    memcpy(slot, value, (size_t)list->width * sizeof(double));
}

double *math_rt_dict_find(const math_rt_list *list, const double *key) {
    int64_t at = math_rt_find_slot(list, key);
    return at < 0 ? NULL : math_rt_value_at(list, at);
}

double *math_rt_dict_at(const math_rt_list *list, const double *key) {
    double *value = math_rt_dict_find(list, key);
    if (value == NULL) {
        math_rt_stop("the dictionary has no such key");
    }
    return value;
}

void math_rt_dict_remove(math_rt_list *list, const double *key) {
    int64_t at = math_rt_find_slot(list, key);
    if (at < 0) {
        return;
    }
    if (list->release != NULL) {
        list->release(math_rt_value_at(list, at));
    }
    if (list->key_release != NULL) {
        list->key_release(math_rt_key_at(list, at));
    }
    list->data[at * math_rt_slot_width(list)] = SLOT_GONE;
    list->count--;
}

/* A new array of the keys of a dictionary. */
math_rt_list *math_rt_dict_keys(const math_rt_list *list) {
    math_rt_list *keys =
        math_rt_array_new(list->key_width, list->count, list->key_retain, list->key_release);
    int64_t width = math_rt_slot_width(list);
    int64_t next = 0;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        const double *from = list->data + slot * width;
        if (from[0] != SLOT_FULL) {
            continue;
        }
        double *to = keys->data + next * list->key_width;
        memcpy(to, from + 1, (size_t)list->key_width * sizeof(double));
        if (keys->retain != NULL) {
            keys->retain(to);
        }
        next++;
    }
    return keys;
}

/* The methods of a text. */

double math_rt_text_count(const math_rt_text *text) {
    int64_t letters = 0;
    for (int64_t at = 0; at < text->length; at++) {
        /* A letter of UTF-8 is 1 first byte and the bytes of the form
           10xxxxxx behind it. */
        letters += ((unsigned char)text->bytes[at] & 0xC0) != 0x80;
    }
    return (double)letters;
}

double math_rt_text_empty(const math_rt_text *text) {
    return text->length == 0 ? 1.0 : 0.0;
}

double math_rt_text_same(const math_rt_text *first, const math_rt_text *second) {
    return math_rt_same_text(first, second) ? 1.0 : 0.0;
}

math_rt_text *math_rt_text_join(const math_rt_text *first, const math_rt_text *second) {
    math_rt_text *text = math_rt_text_make(first->length + second->length);
    memcpy(text->bytes, first->bytes, (size_t)first->length);
    memcpy(text->bytes + first->length, second->bytes, (size_t)second->length);
    return text;
}

static int math_rt_digits(const char **at) {
    const char *start = *at;
    while (**at >= '0' && **at <= '9') {
        (*at)++;
    }
    return *at > start;
}

/* The number a text is, an `R?` at `out`: 0 and the number for `Some`, 1
   for `None`. A number is written as in Math, with a sign in front if
   any, or as `print` writes one that has no end, `inf` or `nan`. */
void math_rt_text_number(const math_rt_text *text, double *out) {
    out[0] = 1;
    out[1] = 0;
    if (strlen(text->bytes) != (size_t)text->length) {
        return;
    }
    const char *start = text->bytes;
    const char *at = start;
    if (*at == '+' || *at == '-') {
        at++;
    }
    if (strcmp(at, "inf") != 0 && strcmp(at, "nan") != 0) {
        if (!math_rt_digits(&at)) {
            return;
        }
        if (*at == '.') {
            at++;
            if (!math_rt_digits(&at)) {
                return;
            }
        }
        if (*at == 'e' || *at == 'E') {
            at++;
            if (*at == '+' || *at == '-') {
                at++;
            }
            if (!math_rt_digits(&at)) {
                return;
            }
        }
        if (*at != 0) {
            return;
        }
    }
    out[0] = 0;
    out[1] = strtod(start, NULL);
}

static void math_rt_text_up(double *element) {
    math_rt_text_retain(math_rt_text_in(element));
}

static void math_rt_text_down(double *element) {
    math_rt_text_release(math_rt_text_in(element));
}

/* A new empty array of texts. */
static math_rt_list *math_rt_texts(void) {
    return math_rt_make(0, 1, 0, math_rt_text_up, math_rt_text_down);
}

static void math_rt_add_text(math_rt_list *list, const char *bytes, int64_t length) {
    *math_rt_push(list) = math_rt_real_of(math_rt_text_new(bytes, length));
}

static int math_rt_blank(char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}

/* The lines of a text, without their ends. An end is `\n` or `\r\n`, and
   the end of the last line is no start of 1 more. */
math_rt_list *math_rt_text_lines(const math_rt_text *text) {
    math_rt_list *lines = math_rt_texts();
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
        math_rt_add_text(lines, text->bytes + start, end - start);
        start = at + 1;
    }
    return lines;
}

/* The words of a text: the pieces between spaces, tabs and ends of
   lines. */
math_rt_list *math_rt_text_words(const math_rt_text *text) {
    math_rt_list *words = math_rt_texts();
    int64_t at = 0;
    while (at < text->length) {
        while (at < text->length && math_rt_blank(text->bytes[at])) {
            at++;
        }
        int64_t start = at;
        while (at < text->length && !math_rt_blank(text->bytes[at])) {
            at++;
        }
        if (at > start) {
            math_rt_add_text(words, text->bytes + start, at - start);
        }
    }
    return words;
}

/* The pieces of a text between each 2 places of `separator`, empty ones
   too. An empty separator gives each letter. */
math_rt_list *math_rt_text_split(const math_rt_text *text, const math_rt_text *separator) {
    math_rt_list *pieces = math_rt_texts();
    int64_t width = separator->length;
    if (width == 0) {
        int64_t start = 0;
        for (int64_t at = 1; at <= text->length; at++) {
            if (at == text->length || ((unsigned char)text->bytes[at] & 0xC0) != 0x80) {
                math_rt_add_text(pieces, text->bytes + start, at - start);
                start = at;
            }
        }
        return pieces;
    }
    int64_t start = 0;
    int64_t at = 0;
    while (at + width <= text->length) {
        if (memcmp(text->bytes + at, separator->bytes, (size_t)width) == 0) {
            math_rt_add_text(pieces, text->bytes + start, at - start);
            at += width;
            start = at;
        } else {
            at++;
        }
    }
    math_rt_add_text(pieces, text->bytes + start, text->length - start);
    return pieces;
}

/* The text without the spaces, tabs and ends of lines at its 2 ends. */
math_rt_text *math_rt_text_trim(math_rt_text *text) {
    int64_t start = 0;
    int64_t end = text->length;
    while (start < end && math_rt_blank(text->bytes[start])) {
        start++;
    }
    while (end > start && math_rt_blank(text->bytes[end - 1])) {
        end--;
    }
    if (start == 0 && end == text->length) {
        math_rt_text_retain(text);
        return text;
    }
    return math_rt_text_new(text->bytes + start, end - start);
}

double math_rt_text_contains(const math_rt_text *text, const math_rt_text *part) {
    for (int64_t at = 0; at + part->length <= text->length; at++) {
        if (memcmp(text->bytes + at, part->bytes, (size_t)part->length) == 0) {
            return 1.0;
        }
    }
    return 0.0;
}

double math_rt_text_starts_with(const math_rt_text *text, const math_rt_text *part) {
    int starts = part->length <= text->length &&
                 memcmp(text->bytes, part->bytes, (size_t)part->length) == 0;
    return starts ? 1.0 : 0.0;
}

double math_rt_text_ends_with(const math_rt_text *text, const math_rt_text *part) {
    int64_t from = text->length - part->length;
    int ends = from >= 0 && memcmp(text->bytes + from, part->bytes, (size_t)part->length) == 0;
    return ends ? 1.0 : 0.0;
}

/* Files. A call that can fail writes a `Result` at `out`: 0 for `Ok`
   and the value it gives, if it gives one, or 1 for `Err` and the text
   of the reason. */

static void math_rt_ok(double *out, double value) {
    out[0] = 0;
    out[1] = value;
}

/* `Err` with a reason like `cannot read data.txt: no such file or
   directory`. `to` is the second path of a call that takes 2. */
static void math_rt_failed(double *out, const char *verb, const math_rt_text *path,
                           const math_rt_text *to, const char *reason) {
    math_rt_bytes message = {NULL, 0, 0};
    math_rt_add_bytes(&message, "cannot ", 7);
    math_rt_add_bytes(&message, verb, strlen(verb));
    math_rt_add_bytes(&message, " ", 1);
    math_rt_add_bytes(&message, path->bytes, (size_t)path->length);
    if (to != NULL) {
        math_rt_add_bytes(&message, " to ", 4);
        math_rt_add_bytes(&message, to->bytes, (size_t)to->length);
    }
    math_rt_add_bytes(&message, ": ", 2);
    size_t start = message.length;
    math_rt_add_bytes(&message, reason, strlen(reason));
    /* C says the reason with a capital first letter, every message of
       Math starts small. */
    if (message.length > start && message.bytes[start] >= 'A' && message.bytes[start] <= 'Z') {
        message.bytes[start] = (char)(message.bytes[start] - 'A' + 'a');
    }
    out[0] = 1;
    out[1] = math_rt_real_of(math_rt_text_new(message.bytes, (int64_t)message.length));
    free(message.bytes);
}

static void math_rt_failed_with(double *out, const char *verb, const math_rt_text *path,
                                const math_rt_text *to, int error) {
    math_rt_failed(out, verb, path, to, strerror(error));
}

/* A text holds no 0 byte, so C reads all of it as a path. */
static int math_rt_path_fits(const math_rt_text *path) {
    return strlen(path->bytes) == (size_t)path->length;
}

static const char *const MATH_RT_ZERO = "the path holds a 0 byte";

/* The kind of what is at a path: 0 for nothing, else the mode of stat. */
static mode_t math_rt_kind(const math_rt_text *path) {
    struct stat info;
    if (!math_rt_path_fits(path) || stat(path->bytes, &info) != 0) {
        return 0;
    }
    return info.st_mode;
}

double math_rt_file_exists(const math_rt_text *path) {
    return S_ISREG(math_rt_kind(path)) ? 1.0 : 0.0;
}

double math_rt_folder_exists(const math_rt_text *path) {
    return S_ISDIR(math_rt_kind(path)) ? 1.0 : 0.0;
}

/* The file at a path, opened for reading. NULL when it cannot be read,
   with the reason at `out`. */
static FILE *math_rt_open_read(const math_rt_text *path, const char *verb,
                               const math_rt_text *to, double *out) {
    if (!math_rt_path_fits(path)) {
        math_rt_failed(out, verb, path, to, MATH_RT_ZERO);
        return NULL;
    }
    if (S_ISDIR(math_rt_kind(path))) {
        math_rt_failed_with(out, verb, path, to, EISDIR);
        return NULL;
    }
    FILE *file = fopen(path->bytes, "rb");
    if (file == NULL) {
        math_rt_failed_with(out, verb, path, to, errno);
    }
    return file;
}

/* Reads all of a file into `into`. 0 on a fault, with errno set. */
static int math_rt_read_all(FILE *file, math_rt_bytes *into) {
    char chunk[65536];
    size_t got;
    while ((got = fread(chunk, 1, sizeof chunk, file)) > 0) {
        math_rt_add_bytes(into, chunk, got);
    }
    return !ferror(file);
}

void math_rt_read_file(const math_rt_text *path, double *out) {
    FILE *file = math_rt_open_read(path, "read", NULL, out);
    if (file == NULL) {
        return;
    }
    math_rt_bytes content = {NULL, 0, 0};
    errno = 0;
    int read = math_rt_read_all(file, &content);
    int error = errno != 0 ? errno : EIO;
    fclose(file);
    if (read) {
        math_rt_ok(out, math_rt_real_of(math_rt_text_new(content.bytes, (int64_t)content.length)));
    } else {
        math_rt_failed_with(out, "read", path, NULL, error);
    }
    free(content.bytes);
}

/* Writes the bytes into the file at a path, which `mode` opens. */
static void math_rt_put(const math_rt_text *path, const char *bytes, size_t length,
                        const char *mode, const char *verb, double *out) {
    if (!math_rt_path_fits(path)) {
        math_rt_failed(out, verb, path, NULL, MATH_RT_ZERO);
        return;
    }
    FILE *file = fopen(path->bytes, mode);
    if (file == NULL) {
        math_rt_failed_with(out, verb, path, NULL, errno);
        return;
    }
    errno = 0;
    int written = fwrite(bytes, 1, length, file) == length;
    int error = errno != 0 ? errno : EIO;
    /* The bytes can wait in a buffer, so a fault can show only at the
       close. */
    int closed = fclose(file) == 0;
    if (written && !closed) {
        error = errno != 0 ? errno : EIO;
    }
    if (written && closed) {
        math_rt_ok(out, 0);
    } else {
        math_rt_failed_with(out, verb, path, NULL, error);
    }
}

void math_rt_write_file(const math_rt_text *path, const math_rt_text *text, double *out) {
    math_rt_put(path, text->bytes, (size_t)text->length, "wb", "write", out);
}

void math_rt_append_file(const math_rt_text *path, const math_rt_text *text, double *out) {
    math_rt_put(path, text->bytes, (size_t)text->length, "ab", "append to", out);
}

void math_rt_remove_file(const math_rt_text *path, double *out) {
    if (!math_rt_path_fits(path)) {
        math_rt_failed(out, "remove", path, NULL, MATH_RT_ZERO);
        return;
    }
    if (S_ISDIR(math_rt_kind(path))) {
        math_rt_failed_with(out, "remove", path, NULL, EISDIR);
        return;
    }
    if (remove(path->bytes) != 0) {
        math_rt_failed_with(out, "remove", path, NULL, errno);
        return;
    }
    math_rt_ok(out, 0);
}

void math_rt_copy_file(const math_rt_text *from, const math_rt_text *to, double *out) {
    FILE *file = math_rt_open_read(from, "copy", to, out);
    if (file == NULL) {
        return;
    }
    math_rt_bytes content = {NULL, 0, 0};
    errno = 0;
    int read = math_rt_read_all(file, &content);
    int error = errno != 0 ? errno : EIO;
    fclose(file);
    if (!read) {
        math_rt_failed_with(out, "copy", from, to, error);
    } else if (!math_rt_path_fits(to)) {
        math_rt_failed(out, "copy", from, to, MATH_RT_ZERO);
    } else {
        math_rt_put(to, content.bytes, content.length, "wb", "write", out);
    }
    free(content.bytes);
}

void math_rt_rename(const math_rt_text *from, const math_rt_text *to, double *out) {
    if (!math_rt_path_fits(from) || !math_rt_path_fits(to)) {
        math_rt_failed(out, "rename", from, to, MATH_RT_ZERO);
        return;
    }
    if (rename(from->bytes, to->bytes) != 0) {
        math_rt_failed_with(out, "rename", from, to, errno);
        return;
    }
    math_rt_ok(out, 0);
}

/* Makes the folder at a path and each folder above it that is missing.
   A folder that is there already is fine. */
void math_rt_make_folder(const math_rt_text *path, double *out) {
    if (!math_rt_path_fits(path)) {
        math_rt_failed(out, "make", path, NULL, MATH_RT_ZERO);
        return;
    }
    if (path->length == 0) {
        math_rt_failed_with(out, "make", path, NULL, ENOENT);
        return;
    }
    char *copy = math_rt_alloc((size_t)path->length + 1);
    memcpy(copy, path->bytes, (size_t)path->length + 1);
    for (char *at = copy + 1;; at++) {
        if (*at != '/' && *at != 0) {
            continue;
        }
        char end = *at;
        *at = 0;
        if (mkdir(copy, 0777) != 0 && errno != EEXIST) {
            math_rt_failed_with(out, "make", path, NULL, errno);
            free(copy);
            return;
        }
        *at = end;
        if (end == 0) {
            break;
        }
    }
    free(copy);
    if (!S_ISDIR(math_rt_kind(path))) {
        math_rt_failed_with(out, "make", path, NULL, EEXIST);
        return;
    }
    math_rt_ok(out, 0);
}

/* Removes the folder at a path, which has to be empty. */
void math_rt_remove_folder(const math_rt_text *path, double *out) {
    if (!math_rt_path_fits(path)) {
        math_rt_failed(out, "remove", path, NULL, MATH_RT_ZERO);
        return;
    }
    if (rmdir(path->bytes) != 0) {
        math_rt_failed_with(out, "remove", path, NULL, errno);
        return;
    }
    math_rt_ok(out, 0);
}

static int math_rt_by_name(const void *first, const void *second) {
    return strcmp(*(char *const *)first, *(char *const *)second);
}

/* The names in the folder at a path, files and folders, in the order of
   their bytes. */
void math_rt_read_folder(const math_rt_text *path, double *out) {
    if (!math_rt_path_fits(path)) {
        math_rt_failed(out, "read", path, NULL, MATH_RT_ZERO);
        return;
    }
    DIR *folder = opendir(path->bytes);
    if (folder == NULL) {
        math_rt_failed_with(out, "read", path, NULL, errno);
        return;
    }
    char **names = NULL;
    size_t count = 0;
    size_t capacity = 0;
    struct dirent *entry;
    while ((entry = readdir(folder)) != NULL) {
        if (strcmp(entry->d_name, ".") == 0 || strcmp(entry->d_name, "..") == 0) {
            continue;
        }
        if (count == capacity) {
            capacity = capacity < 16 ? 16 : capacity * 2;
            char **grown = realloc(names, capacity * sizeof *names);
            if (grown == NULL) {
                math_rt_stop("out of memory");
            }
            names = grown;
        }
        size_t length = strlen(entry->d_name);
        names[count] = math_rt_alloc(length + 1);
        memcpy(names[count], entry->d_name, length + 1);
        count++;
    }
    closedir(folder);
    if (count > 0) {
        qsort(names, count, sizeof *names, math_rt_by_name);
    }
    math_rt_list *list = math_rt_texts();
    for (size_t at = 0; at < count; at++) {
        math_rt_add_text(list, names[at], (int64_t)strlen(names[at]));
        free(names[at]);
    }
    free(names);
    math_rt_ok(out, math_rt_real_of(list));
}
