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
#include <time.h>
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

/* Where every write goes: to stdout, to stderr, or into the text that a
   text in quotes with values in braces is made into. A struct with a
   method `text` is written by code of the program, which can make a text
   of its own and print, so each level is a text that is made or a stream
   again, and a write goes to the top level. */
enum { MATH_RT_STDOUT, MATH_RT_TEXT, MATH_RT_STDERR };

typedef struct {
    math_rt_bytes bytes;
    int to;
} math_rt_level;

static math_rt_level *math_rt_levels = NULL;
static size_t math_rt_depth = 0;
static size_t math_rt_room = 0;

static void math_rt_level_push(int to) {
    if (math_rt_depth == math_rt_room) {
        size_t room = math_rt_room < 4 ? 4 : math_rt_room * 2;
        math_rt_level *grown = realloc(math_rt_levels, room * sizeof *grown);
        if (grown == NULL) {
            math_rt_stop("out of memory");
        }
        memset(grown + math_rt_room, 0, (room - math_rt_room) * sizeof *grown);
        math_rt_levels = grown;
        math_rt_room = room;
    }
    math_rt_level *level = &math_rt_levels[math_rt_depth++];
    level->to = to;
    level->bytes.length = 0;
}

static void math_rt_emit(const char *bytes, size_t length) {
    int to = math_rt_depth > 0 ? math_rt_levels[math_rt_depth - 1].to : MATH_RT_STDOUT;
    if (to == MATH_RT_TEXT) {
        math_rt_add_bytes(&math_rt_levels[math_rt_depth - 1].bytes, bytes, length);
    } else {
        fwrite(bytes, 1, length, to == MATH_RT_STDERR ? stderr : stdout);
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

/* An `F32`, which a value of Math holds as the double of the same value.
   It is written with the fewest digits that read back as the same float,
   so 0.1 prints as 0.1. */
void math_rt_write_single(double value) {
    float single = (float)value;
    if (isnan(single) || isinf(single) || single == 0) {
        math_rt_write_real(value);
        return;
    }
    char text[64];
    int digits = 1;
    for (; digits < 9; digits++) {
        snprintf(text, sizeof text, "%.*e", digits - 1, (double)single);
        if (strtof(text, NULL) == single) {
            break;
        }
    }
    snprintf(text, sizeof text, "%.*e", digits - 1, (double)single);
    int exponent = atoi(strchr(text, 'e') + 1);
    if (exponent >= -5 && exponent < 9) {
        int decimals = digits - 1 - exponent;
        snprintf(text, sizeof text, "%.*f", decimals > 0 ? decimals : 0, (double)single);
    }
    math_rt_write_text(text);
}

/* Whole numbers. A value of Math holds one of up to 64 bits as 1 real
   with its bits, and one of 128 bits as 2 reals, the low half first. */

typedef unsigned __int128 math_rt_wide;

/* Stops the program with a message the compiler wrote, like the one for
   a sum that left the range of its type. */
void math_rt_fail(const char *message) {
    math_rt_stop(message);
}

/* Writes a whole number of 128 bits. With `is_signed` its top bit says
   it is below 0. */
void math_rt_write_whole(uint64_t low, uint64_t high, int64_t is_signed) {
    math_rt_wide value = ((math_rt_wide)high << 64) | low;
    char text[48];
    size_t at = sizeof text;
    int negative = is_signed && (high >> 63) != 0;
    if (negative) {
        value = -value;
    }
    do {
        text[--at] = (char)('0' + (int)(value % 10));
        value /= 10;
    } while (value != 0);
    if (negative) {
        text[--at] = '-';
    }
    math_rt_emit(text + at, sizeof text - at);
}

/* The rest of a division of 2 reals, with the sign of the first one. */
double math_rt_rest(double value, double by) {
    return fmod(value, by);
}

/* The biggest value of a whole number type of `bits` bits. */
static math_rt_wide math_rt_most(int64_t is_signed, int64_t bits) {
    if (is_signed) {
        return ((math_rt_wide)1 << (bits - 1)) - 1;
    }
    return bits == 128 ? ~(math_rt_wide)0 : (((math_rt_wide)1 << bits) - 1);
}

/* A whole number to the power `power`, in a type of `bits` bits. It
   squares the base for each bit of the power, so a big power takes few
   steps. A result that leaves the type stops the program with
   `message`. */
static math_rt_wide math_rt_power_wide(math_rt_wide base, math_rt_wide power, int64_t is_signed,
                                       int64_t bits, const char *message) {
    int negative = is_signed && (__int128)base < 0;
    math_rt_wide size = negative ? -base : base;
    int odd = (int)(power & 1);
    /* The biggest size the result can have. A type with a sign holds 1
       more below 0 than above, and the result is below 0 for a base
       below 0 with an odd power. */
    math_rt_wide limit = math_rt_most(is_signed, bits) + (negative && odd ? 1 : 0);
    math_rt_wide result = 1;
    /* The squared base left the limit, so every use of it does too. */
    int high = size > limit;
    while (power != 0) {
        if (power & 1) {
            if (high || (size != 0 && result > limit / size)) {
                math_rt_stop(message);
            }
            result *= size;
        }
        power >>= 1;
        if (power != 0 && !high) {
            if (size != 0 && size > limit / size) {
                high = 1;
            } else {
                size *= size;
            }
        }
    }
    return negative && odd ? -result : result;
}

/* `base` to the power `power` for whole numbers of up to 64 bits. */
int64_t math_rt_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits,
                      const char *message) {
    if (is_signed && power < 0) {
        math_rt_stop("a whole number has no power below 0");
    }
    math_rt_wide wide_base = is_signed ? (math_rt_wide)(__int128)base : (math_rt_wide)(uint64_t)base;
    return (int64_t)math_rt_power_wide(wide_base, (math_rt_wide)(uint64_t)power, is_signed, bits,
                                       message);
}

/* The product of 2 whole numbers of 128 bits with no sign at `out`, and 1
   when it does not fit 128 bits. The check is written out, the helper the
   C compiler has for it is not in the system library of every machine. */
static int math_rt_times(math_rt_wide first, math_rt_wide second, math_rt_wide *out) {
    *out = first * second;
    return first != 0 && second > ~(math_rt_wide)0 / first;
}

enum { WIDE_ADD = 0, WIDE_SUBTRACT = 1, WIDE_MULTIPLY = 2, WIDE_DIVIDE = 3, WIDE_REST = 4, WIDE_POWER = 5 };

/* A sign between 2 whole numbers of 128 bits. The result goes to `out`.
   One that leaves the type stops the program with `message`. */
void math_rt_wide_sign(int64_t op, int64_t is_signed, const uint64_t *left, const uint64_t *right,
                       uint64_t *out, const char *message) {
    math_rt_wide first = ((math_rt_wide)left[1] << 64) | left[0];
    math_rt_wide second = ((math_rt_wide)right[1] << 64) | right[0];
    math_rt_wide result = 0;
    int over = 0;
    if ((op == WIDE_DIVIDE || op == WIDE_REST) && second == 0) {
        math_rt_stop("division by 0");
    }
    if (is_signed) {
        __int128 a = (__int128)first;
        __int128 b = (__int128)second;
        __int128 made = 0;
        __int128 least = (__int128)((math_rt_wide)1 << 127);
        switch (op) {
        case WIDE_ADD:
            over = __builtin_add_overflow(a, b, &made);
            break;
        case WIDE_SUBTRACT:
            over = __builtin_sub_overflow(a, b, &made);
            break;
        case WIDE_MULTIPLY: {
            /* The sizes are multiplied, and the product gets the sign.
               Below 0 the type holds 1 more than above. */
            int negative = (a < 0) != (b < 0);
            math_rt_wide size = 0;
            over = math_rt_times(a < 0 ? -first : first, b < 0 ? -second : second, &size);
            over = over || size > ((math_rt_wide)1 << 127) - (negative ? 0 : 1);
            made = (__int128)(negative ? -size : size);
            break;
        }
        case WIDE_DIVIDE:
            over = a == least && b == -1;
            made = over ? 0 : a / b;
            break;
        case WIDE_REST:
            made = b == -1 ? 0 : a % b;
            break;
        default:
            if (b < 0) {
                math_rt_stop("a whole number has no power below 0");
            }
            made = (__int128)math_rt_power_wide(first, second, 1, 128, message);
            break;
        }
        result = (math_rt_wide)made;
    } else {
        switch (op) {
        case WIDE_ADD:
            over = __builtin_add_overflow(first, second, &result);
            break;
        case WIDE_SUBTRACT:
            over = __builtin_sub_overflow(first, second, &result);
            break;
        case WIDE_MULTIPLY:
            over = math_rt_times(first, second, &result);
            break;
        case WIDE_DIVIDE:
            result = first / second;
            break;
        case WIDE_REST:
            result = first % second;
            break;
        default:
            result = math_rt_power_wide(first, second, 0, 128, message);
            break;
        }
    }
    if (over) {
        math_rt_stop(message);
    }
    out[0] = (uint64_t)result;
    out[1] = (uint64_t)(result >> 64);
}

/* A whole number of 128 bits with its bits moved up or down by `by`,
   which is below 128. With a sign the bits that come in from the top are
   the sign. */
void math_rt_wide_shift(int64_t up, int64_t is_signed, const uint64_t *value, uint64_t by,
                        uint64_t *out) {
    math_rt_wide moved = ((math_rt_wide)value[1] << 64) | value[0];
    if (up) {
        moved <<= by;
    } else if (is_signed) {
        moved = (math_rt_wide)((__int128)moved >> by);
    } else {
        moved >>= by;
    }
    out[0] = (uint64_t)moved;
    out[1] = (uint64_t)(moved >> 64);
}

/* A whole number of 128 bits as the nearest real. */
double math_rt_wide_to_real(uint64_t low, uint64_t high, int64_t is_signed) {
    math_rt_wide value = ((math_rt_wide)high << 64) | low;
    return is_signed ? (double)(__int128)value : (double)value;
}

/* A real as a whole number of 128 bits at `out`, with what stands behind
   its dot dropped. One that does not fit stops the program with
   `message`. */
void math_rt_real_to_wide(double value, int64_t is_signed, uint64_t *out, const char *message) {
    double whole = trunc(value);
    /* 2 to the power 127 and 128, which a double holds exactly. */
    double top = is_signed ? 0x1p127 : 0x1p128;
    double bottom = is_signed ? -0x1p127 : 0.0;
    if (!(whole >= bottom && whole < top)) {
        math_rt_stop(message);
    }
    math_rt_wide result = is_signed ? (math_rt_wide)(__int128)whole : (math_rt_wide)whole;
    out[0] = (uint64_t)result;
    out[1] = (uint64_t)(result >> 64);
}

/* Texts. A value of Math holds the address of a Text. 2 values share a
   text with no copy, and only `+=` on a text that 1 value holds changes it.
   It counts the values that use it and is freed at a count of 0. The bytes
   are UTF-8 with a 0 byte behind them, so a C call can take them as a
   path. */

typedef struct {
    int64_t refs;
    int64_t length;
    /* How many bytes fit in front of the 0 byte, which `+=` fills. */
    int64_t room;
    char bytes[];
} math_rt_text;

static math_rt_text *math_rt_text_make(int64_t length) {
    math_rt_text *text = math_rt_alloc(sizeof(math_rt_text) + (size_t)length + 1);
    text->refs = 1;
    text->length = length;
    text->room = length;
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

math_rt_text *math_rt_text_of_c(const char *bytes) {
    if (bytes == NULL) {
        return NULL;
    }
    return math_rt_text_new(bytes, (int64_t)strlen(bytes));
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
    math_rt_level_push(MATH_RT_TEXT);
}

math_rt_text *math_rt_end(void) {
    math_rt_level *level = &math_rt_levels[--math_rt_depth];
    return math_rt_text_new(level->bytes.bytes, (int64_t)level->bytes.length);
}

/* The writes go to stdout until math_rt_resume. */
void math_rt_pause(void) {
    math_rt_level_push(MATH_RT_STDOUT);
}

void math_rt_resume(void) {
    math_rt_depth--;
}

/* The writes go to stderr until math_rt_error_end. What the program
   printed to stdout comes out first, so the 2 keep their order. */
void math_rt_error_begin(void) {
    fflush(stdout);
    math_rt_level_push(MATH_RT_STDERR);
}

void math_rt_error_end(void) {
    math_rt_depth--;
}

/* Ends the program after the message of a failed `expect`, which went to
   stderr. */
void math_rt_expect_failed(void) {
    exit(1);
}

/* The number of the test that a test program runs, from its first
   argument. With no argument it gives -1, and the program lists the
   names of its `count` tests. */
int64_t math_rt_test_pick(int64_t count, int64_t argc, char **argv) {
    if (argc < 2) {
        return -1;
    }
    char *end = NULL;
    errno = 0;
    long long number = strtoll(argv[1], &end, 10);
    if (errno != 0 || end == argv[1] || *end != 0 || number < 0 || number >= count) {
        math_rt_stop("a test program takes the number of 1 of its tests");
    }
    return (int64_t)number;
}

/* The value of the environment variable `name`, NULL when it is not set.
   No variable has a 0 byte in its name. */
math_rt_text *math_rt_env(const math_rt_text *name) {
    if (memchr(name->bytes, 0, (size_t)name->length) != NULL) {
        return NULL;
    }
    return math_rt_text_of_c(getenv(name->bytes));
}

/* The next line of stdin without its `\n` or `\r\n`, NULL at the end of
   the input. */
math_rt_text *math_rt_read_line(void) {
    fflush(stdout);
    char *bytes = NULL;
    size_t room = 0;
    ssize_t got = getline(&bytes, &room, stdin);
    if (got < 0) {
        free(bytes);
        return NULL;
    }
    size_t length = (size_t)got;
    if (length > 0 && bytes[length - 1] == '\n') {
        length--;
        if (length > 0 && bytes[length - 1] == '\r') {
            length--;
        }
    }
    math_rt_text *text = math_rt_text_new(bytes, (int64_t)length);
    free(bytes);
    return text;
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

/* Stops the program with the letters of a text as the message, like the
   reason of an `Err` that reached `main`. */
void math_rt_fail_text(const math_rt_text *text) {
    fflush(stdout);
    fprintf(stderr, "error: %.*s\n", (int)text->length, text->bytes);
    exit(1);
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

/* The same for a real that holds the bits of a whole number. Each bit
   counts there, so 2 keys are the same only when all their bits are. */
uint64_t math_rt_mix_bits(uint64_t hash, uint64_t bits) {
    return math_rt_mix(hash, bits);
}

int64_t math_rt_same_bits(uint64_t first, uint64_t second) {
    return first == second;
}

int64_t math_rt_same_text(const math_rt_text *first, const math_rt_text *second) {
    return first == second || (first->length == second->length &&
                                memcmp(first->bytes, second->bytes, (size_t)first->length) == 0);
}

/* The order of 2 texts by their bytes: below 0 when the first goes in
   front, 0 when they are the same. A text that starts another one goes
   in front of it. */
static int math_rt_text_compare(const math_rt_text *first, const math_rt_text *second) {
    int64_t shared = first->length < second->length ? first->length : second->length;
    int found = memcmp(first->bytes, second->bytes, (size_t)shared);
    if (found != 0) {
        return found;
    }
    return (first->length > second->length) - (first->length < second->length);
}

double math_rt_text_order(const math_rt_text *first, const math_rt_text *second) {
    int found = math_rt_text_compare(first, second);
    return (double)((found > 0) - (found < 0));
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
    if (list->key_same != NULL) {
        /* The helpers of the key know what each real holds, and a real
           with the bits of a whole number or an address stays as it is. */
        memcpy(slot + 1, key, (size_t)list->key_width * sizeof(double));
    } else {
        for (int64_t real = 0; real < list->key_width; real++) {
            slot[1 + real] = math_rt_plain(key[real]);
        }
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

/* Functions as values. A value of Math holds the address of a Closure:
   the code of the function, and a copy of each name of the code around it
   that the function uses. It counts the values that use it and is freed
   at a count of 0. */

typedef struct {
    int64_t refs;
    /* The code, which takes the value itself as its first real. */
    void *code;
    /* Drops the copies. NULL when none of them holds a list, a text or a
       function. */
    math_rt_each drop;
    double copies[];
} math_rt_closure;

/* A new function value with room for `count` reals of copies, which the
   caller fills. */
math_rt_closure *math_rt_closure_new(void *code, math_rt_each drop, int64_t count) {
    math_rt_closure *closure =
        math_rt_alloc(sizeof(math_rt_closure) + (size_t)count * sizeof(double));
    closure->refs = 1;
    closure->code = code;
    closure->drop = drop;
    math_rt_live++;
    return closure;
}

void math_rt_closure_retain(math_rt_closure *closure) {
    if (closure != NULL) {
        closure->refs++;
    }
}

void math_rt_closure_release(math_rt_closure *closure) {
    if (closure == NULL || --closure->refs > 0) {
        return;
    }
    if (closure->drop != NULL) {
        closure->drop(closure->copies);
    }
    free(closure);
    math_rt_live--;
}

/* A heap: the value of 1 owner in a block of its own. When the owner
   drops it, the lists inside the value are dropped and `live` becomes 0.
   The block stays until the last `Weak` that points to it goes, so a
   `Weak` always reads a block, which tells whether its value is there.
   `busy` counts the code that works inside the value, and `moved` says a
   changing method holds the value. The code generator reads these fields
   by their places, so their order stays. */

typedef struct {
    int64_t live;
    int64_t weak;
    int64_t busy;
    int64_t moved;
    /* Counts down the lists inside the value. NULL when it holds none. */
    math_rt_each release;
    double value[];
} math_rt_heap;

/* A new heap with room for `width` reals, which the caller fills. */
math_rt_heap *math_rt_heap_new(int64_t width, math_rt_each release) {
    math_rt_heap *heap = math_rt_alloc(sizeof(math_rt_heap) + (size_t)width * sizeof(double));
    heap->live = 1;
    heap->weak = 0;
    heap->busy = 0;
    heap->moved = 0;
    heap->release = release;
    math_rt_live++;
    return heap;
}

static void math_rt_heap_free(math_rt_heap *heap) {
    free(heap);
    math_rt_live--;
}

/* The owner drops the heap. The value can hold the last `Weak` to its own
   block, so the block is held by 1 more `Weak` while the value goes. */
void math_rt_heap_drop(math_rt_heap *heap) {
    if (heap == NULL) {
        return;
    }
    heap->live = 0;
    heap->weak++;
    if (heap->release != NULL) {
        heap->release(heap->value);
    }
    if (--heap->weak == 0) {
        math_rt_heap_free(heap);
    }
}

void math_rt_weak_retain(math_rt_heap *heap) {
    if (heap != NULL) {
        heap->weak++;
    }
}

void math_rt_weak_release(math_rt_heap *heap) {
    if (heap == NULL) {
        return;
    }
    if (--heap->weak == 0 && !heap->live) {
        math_rt_heap_free(heap);
    }
}

/* 1 when the `Weak` is not empty and the value it points to is there. */
int64_t math_rt_weak_alive(const math_rt_heap *heap) {
    return heap != NULL && heap->live;
}

/* Stops the program at a use of a heap that cannot be used now. `name`
   is the type of its value as the source writes it. */
void math_rt_heap_stop(const math_rt_heap *heap, const char *name) {
    char message[256];
    if (heap == NULL) {
        snprintf(message, sizeof message, "this `Weak<%s>` is empty", name);
    } else if (!heap->live) {
        snprintf(message, sizeof message, "the `%s` of this `Weak` is gone", name);
    } else if (heap->moved) {
        snprintf(message, sizeof message, "this `%s` is in use by a changing method", name);
    } else {
        snprintf(message, sizeof message,
                 "this `%s` is in use by a loop or a call, so it cannot change now", name);
    }
    math_rt_stop(message);
}

/* The code generator never copies a heap. A copy would give its value 2
   owners, so this stops the program in place of one. */
void math_rt_heap_copied(void) {
    math_rt_stop("a heap was copied, which the checker should have refused");
}

/* Numbers of chance. Each number is made from a state of 64 bits, which
   a step moves on. A program that never calls `seed` starts from the
   clock, so each run gets other numbers. */

static uint64_t math_rt_chance = 0;
static int math_rt_chance_set = 0;

/* Makes the numbers of `random` start again from the bits of `start`. */
void math_rt_seed(uint64_t start) {
    math_rt_chance = start;
    math_rt_chance_set = 1;
}

/* A real number from 0 up to 1, never 1 itself. */
double math_rt_random(void) {
    if (!math_rt_chance_set) {
        struct timespec now;
        clock_gettime(CLOCK_REALTIME, &now);
        uint64_t nanos = (uint64_t)now.tv_sec * 1000000000u + (uint64_t)now.tv_nsec;
        math_rt_seed(nanos ^ ((uint64_t)getpid() << 32));
    }
    math_rt_chance += 0x9e3779b97f4a7c15u;
    uint64_t value = math_rt_chance;
    value = (value ^ (value >> 30)) * 0xbf58476d1ce4e5b9u;
    value = (value ^ (value >> 27)) * 0x94d049bb133111ebu;
    value ^= value >> 31;
    /* The top 53 bits, as many as a real holds exactly. */
    return (double)(value >> 11) * 0x1p-53;
}

/* Time. A moment is the milliseconds since 1970-01-01 00:00 in UTC. */

/* The seconds of a clock that only goes on, also when the time of the
   system is set back. */
double math_rt_clock(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (double)now.tv_sec + (double)now.tv_nsec / 1e9;
}

/* Waits the seconds. A number that is not above 0 waits nothing. */
void math_rt_sleep(double seconds) {
    if (!(seconds > 0)) {
        return;
    }
    /* About 31 million years, so the seconds fit into a time_t. */
    if (seconds > 1e15) {
        seconds = 1e15;
    }
    struct timespec wait;
    wait.tv_sec = (time_t)seconds;
    wait.tv_nsec = (long)((seconds - (double)wait.tv_sec) * 1e9);
    while (nanosleep(&wait, &wait) == -1 && errno == EINTR) {
    }
}

int64_t math_rt_now(void) {
    struct timespec now;
    clock_gettime(CLOCK_REALTIME, &now);
    return (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

/* The seconds the clock of this place is ahead of UTC at a moment. The
   field tm_gmtoff that says it is no part of POSIX, so the 2 clocks are
   compared. */
int64_t math_rt_zone(int64_t stamp) {
    int64_t whole = stamp / 1000 - (stamp % 1000 < 0);
    time_t seconds = (time_t)whole;
    struct tm utc;
    struct tm local;
    if (gmtime_r(&seconds, &utc) == NULL || localtime_r(&seconds, &local) == NULL) {
        return 0;
    }
    int64_t days = local.tm_yday - utc.tm_yday;
    /* The 2 clocks are at most a day apart, so another year is the day
       next to it. */
    if (local.tm_year != utc.tm_year) {
        days = local.tm_year > utc.tm_year ? 1 : -1;
    }
    int64_t hours = days * 24 + local.tm_hour - utc.tm_hour;
    int64_t minutes = hours * 60 + local.tm_min - utc.tm_min;
    return minutes * 60 + local.tm_sec - utc.tm_sec;
}

/* A part of a date as the int of struct tm. A part too big for an int
   stops the program. */
static int math_rt_time_part(int64_t part, int64_t less) {
    int64_t value = part - less;
    if (value < INT32_MIN || value > INT32_MAX) {
        char message[96];
        snprintf(message, sizeof message, "the part %lld of a time is too big", (long long)part);
        math_rt_stop(message);
    }
    return (int)value;
}

/* The moment of a date on the clock of this place. A part past its end
   goes on into the next part, like the 32nd day of a month into the next
   month. */
int64_t math_rt_local(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute,
                      int64_t second) {
    struct tm parts;
    memset(&parts, 0, sizeof parts);
    parts.tm_year = math_rt_time_part(year, 1900);
    parts.tm_mon = math_rt_time_part(month, 1);
    parts.tm_mday = math_rt_time_part(day, 0);
    parts.tm_hour = math_rt_time_part(hour, 0);
    parts.tm_min = math_rt_time_part(minute, 0);
    parts.tm_sec = math_rt_time_part(second, 0);
    /* The system says if summer time holds on that date. */
    parts.tm_isdst = -1;
    return (int64_t)mktime(&parts) * 1000;
}

/* The methods of an array. */

/* An index a method takes, which has to be from 0 to `most`. */
static int64_t math_rt_place(const math_rt_list *list, double index, int64_t most) {
    if (!(index >= 0 && index <= (double)most)) {
        char message[96];
        snprintf(message, sizeof message,
                 "the index %g is out of range of an array of %lld elements", index,
                 (long long)list->count);
        math_rt_stop(message);
    }
    return (int64_t)index;
}

/* Takes the element at an index out of an array that only 1 value uses. */
void math_rt_remove_at(math_rt_list *list, double index) {
    int64_t at = math_rt_place(list, index, list->count - 1);
    double *slot = list->data + at * list->width;
    if (list->release != NULL) {
        list->release(slot);
    }
    size_t behind = (size_t)((list->count - at - 1) * list->width);
    memmove(slot, slot + list->width, behind * sizeof(double));
    list->count--;
}

/* Room for a new element at an index of an array that only 1 value uses,
   which the caller fills. The elements from there on move up by 1. */
double *math_rt_insert_at(math_rt_list *list, double index) {
    int64_t at = math_rt_place(list, index, list->count);
    math_rt_push(list);
    double *slot = list->data + at * list->width;
    size_t behind = (size_t)((list->count - at - 1) * list->width);
    memmove(slot + list->width, slot, behind * sizeof(double));
    return slot;
}

/* Takes the last element off an array that only 1 value uses. Gives its
   place, whose value the caller takes over, or NULL for an empty array. */
double *math_rt_pop(math_rt_list *list) {
    if (list->count == 0) {
        return NULL;
    }
    list->count--;
    return list->data + list->count * list->width;
}

/* The first element of an array, or with `last` its last one. NULL for
   an empty array. */
double *math_rt_edge(const math_rt_list *list, int64_t last) {
    if (list->count == 0) {
        return NULL;
    }
    return list->data + (last ? list->count - 1 : 0) * list->width;
}

/* The index of the first element that is the same as the one at `value`,
   or -1. `same` compares 2 elements that hold a text or a whole number,
   NULL for an element whose bits say all. */
double math_rt_index_of(const math_rt_list *list, const double *value, math_rt_key_same same) {
    for (int64_t at = 0; at < list->count; at++) {
        const double *element = list->data + at * list->width;
        if (same != NULL) {
            if (same(element, value) != 0) {
                return (double)at;
            }
            continue;
        }
        int64_t real = 0;
        while (real < list->width && math_rt_same_real(element[real], value[real])) {
            real++;
        }
        if (real == list->width) {
            return (double)at;
        }
    }
    return -1;
}

/* A new array with `count` elements of an array, from the element `from`
   on. Each is counted up. */
static math_rt_list *math_rt_part(const math_rt_list *list, int64_t from, int64_t count) {
    math_rt_list *part = math_rt_array_new(list->width, count, list->retain, list->release);
    size_t reals = (size_t)(count * list->width);
    if (reals > 0) {
        memcpy(part->data, list->data + from * list->width, reals * sizeof(double));
    }
    if (part->retain != NULL) {
        for (int64_t at = 0; at < count; at++) {
            part->retain(part->data + at * part->width);
        }
    }
    return part;
}

/* The elements from the index `from` to the index `to`, both in. With
   `to` below `from` there are none. */
math_rt_list *math_rt_slice(const math_rt_list *list, double from, double to) {
    if (to < from) {
        return math_rt_part(list, 0, 0);
    }
    if (!(from >= 0 && to < (double)list->count)) {
        char message[128];
        snprintf(message, sizeof message,
                 "the slice %g to %g is out of range of an array of %lld elements", from, to,
                 (long long)list->count);
        math_rt_stop(message);
    }
    return math_rt_part(list, (int64_t)from, (int64_t)to - (int64_t)from + 1);
}

math_rt_list *math_rt_reversed(const math_rt_list *list) {
    math_rt_list *made = math_rt_part(list, 0, list->count);
    size_t bytes = (size_t)list->width * sizeof(double);
    for (int64_t at = 0; at < list->count; at++) {
        const double *from = list->data + (list->count - 1 - at) * list->width;
        memcpy(made->data + at * list->width, from, bytes);
    }
    return made;
}

/* The function the compiler makes for `sorted_by`: it gives 2 elements to
   a function value of the program and says if the first goes in front. */
typedef int64_t (*math_rt_less)(const void *, const double *, const double *);

/* The orders `sorted` knows, by what an element is. */
enum {
    ORDER_REAL = 0,
    ORDER_SIGNED = 1,
    ORDER_UNSIGNED = 2,
    ORDER_WIDE_SIGNED = 3,
    ORDER_WIDE_UNSIGNED = 4,
    ORDER_TEXT = 5
};

/* What a sort asks to put 2 elements in order: a function of the program,
   or with none an order `sorted` knows. */
typedef struct {
    int64_t kind;
    math_rt_less less;
    const void *closure;
} math_rt_order;

static math_rt_wide math_rt_wide_in(const double *reals) {
    uint64_t halves[2];
    memcpy(halves, reals, sizeof halves);
    return ((math_rt_wide)halves[1] << 64) | halves[0];
}

/* The element at `first` goes in front of the one at `second`. */
static int math_rt_before(const math_rt_order *order, const double *first, const double *second) {
    if (order->less != NULL) {
        return order->less(order->closure, first, second) != 0;
    }
    switch (order->kind) {
    case ORDER_REAL:
        return first[0] < second[0];
    case ORDER_SIGNED: {
        int64_t one;
        int64_t other;
        memcpy(&one, first, sizeof one);
        memcpy(&other, second, sizeof other);
        return one < other;
    }
    case ORDER_UNSIGNED: {
        uint64_t one;
        uint64_t other;
        memcpy(&one, first, sizeof one);
        memcpy(&other, second, sizeof other);
        return one < other;
    }
    case ORDER_WIDE_SIGNED:
        return (__int128)math_rt_wide_in(first) < (__int128)math_rt_wide_in(second);
    case ORDER_WIDE_UNSIGNED:
        return math_rt_wide_in(first) < math_rt_wide_in(second);
    default:
        return math_rt_text_compare(math_rt_text_in(first), math_rt_text_in(second)) < 0;
    }
}

/* Sorts `count` elements of `width` reals at `data`, with `spare` as room
   for half of them. 2 elements that neither goes in front of the other
   keep their order. */
static void math_rt_merge_sort(double *data, double *spare, int64_t count, int64_t width,
                               const math_rt_order *order) {
    if (count < 2) {
        return;
    }
    int64_t half = count / 2;
    math_rt_merge_sort(data, spare, half, width, order);
    math_rt_merge_sort(data + half * width, spare, count - half, width, order);
    size_t bytes = (size_t)width * sizeof(double);
    memcpy(spare, data, (size_t)half * bytes);
    int64_t left = 0;
    int64_t right = half;
    int64_t to = 0;
    /* The left half waits in the spare room, so a write never reaches an
       element of the right half that is not read yet. */
    while (left < half && right < count) {
        if (math_rt_before(order, data + right * width, spare + left * width)) {
            memmove(data + to * width, data + right * width, bytes);
            right++;
        } else {
            memcpy(data + to * width, spare + left * width, bytes);
            left++;
        }
        to++;
    }
    while (left < half) {
        memcpy(data + to * width, spare + left * width, bytes);
        left++;
        to++;
    }
}

static math_rt_list *math_rt_sort(const math_rt_list *list, const math_rt_order *order) {
    math_rt_list *sorted = math_rt_part(list, 0, list->count);
    double *spare = math_rt_alloc((size_t)(list->count * list->width) * sizeof(double));
    math_rt_merge_sort(sorted->data, spare, sorted->count, sorted->width, order);
    free(spare);
    return sorted;
}

/* A new array with the elements in the order `kind` names. */
math_rt_list *math_rt_sorted(const math_rt_list *list, int64_t kind) {
    math_rt_order order = {kind, NULL, NULL};
    return math_rt_sort(list, &order);
}

/* A new array with the elements in the order of a function value. */
math_rt_list *math_rt_sorted_by(const math_rt_list *list, math_rt_less less,
                                const void *closure) {
    math_rt_order order = {0, less, closure};
    return math_rt_sort(list, &order);
}

/* 1 text of the texts of an array, with `separator` between each 2. */
math_rt_text *math_rt_texts_join(const math_rt_list *list, const math_rt_text *separator) {
    int64_t length = 0;
    for (int64_t at = 0; at < list->count; at++) {
        length += math_rt_text_in(list->data + at)->length;
    }
    if (list->count > 1) {
        length += (list->count - 1) * separator->length;
    }
    math_rt_text *joined = math_rt_text_make(length);
    char *to = joined->bytes;
    for (int64_t at = 0; at < list->count; at++) {
        if (at > 0 && separator->length > 0) {
            memcpy(to, separator->bytes, (size_t)separator->length);
            to += separator->length;
        }
        const math_rt_text *piece = math_rt_text_in(list->data + at);
        if (piece->length > 0) {
            memcpy(to, piece->bytes, (size_t)piece->length);
            to += piece->length;
        }
    }
    return joined;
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

/* `+=`: `added` bytes at `bytes` behind the ones of `text`, which the
   place of `text` gives up. A text that only this place holds grows where
   it is, into room that doubles when it is full, so a text that grows
   piece by piece is copied only a few times. The bytes may be the ones of
   `text` itself. */
math_rt_text *math_rt_text_append_bytes(math_rt_text *text, const char *bytes, int64_t added) {
    if (added == 0) {
        return text;
    }
    int64_t length = text->length + added;
    int64_t before = text->length;
    if (text->refs == 1 && length <= text->room) {
        memcpy(text->bytes + before, bytes, (size_t)added);
    } else if (text->refs == 1) {
        int64_t room = text->room < 16 ? 32 : text->room * 2;
        if (room < length) {
            room = length;
        }
        int same = bytes == text->bytes;
        math_rt_text *grown = realloc(text, sizeof(math_rt_text) + (size_t)room + 1);
        if (grown == NULL) {
            math_rt_stop("out of memory");
        }
        grown->room = room;
        memcpy(grown->bytes + before, same ? grown->bytes : bytes, (size_t)added);
        text = grown;
    } else {
        math_rt_text *made = math_rt_text_make(length);
        memcpy(made->bytes, text->bytes, (size_t)before);
        memcpy(made->bytes + before, bytes, (size_t)added);
        text->refs--;
        return made;
    }
    text->length = length;
    text->bytes[length] = 0;
    return text;
}

math_rt_text *math_rt_text_append(math_rt_text *text, const math_rt_text *piece) {
    return math_rt_text_append_bytes(text, piece->bytes, piece->length);
}

/* 1 when the text holds exactly the `length` bytes at `bytes`. */
double math_rt_text_is(const math_rt_text *text, const char *bytes, int64_t length) {
    int same = text->length == length && memcmp(text->bytes, bytes, (size_t)length) == 0;
    return same ? 1.0 : 0.0;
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

/* Bytes. A place comes as a real number from the program, so each
   function checks that it is whole and in range. */

double math_rt_text_size(const math_rt_text *text) {
    return (double)text->length;
}

static int math_rt_whole(double number) {
    return (double)(int64_t)number == number;
}

double math_rt_text_byte(const math_rt_text *text, double at) {
    if (!(at >= 0 && at < (double)text->length) || !math_rt_whole(at)) {
        char message[128];
        snprintf(message, sizeof message, "the byte %g is out of range of a text of %lld bytes",
                 at, (long long)text->length);
        math_rt_stop(message);
    }
    return (double)(unsigned char)text->bytes[(int64_t)at];
}

/* A byte in the middle of a letter, which is no first byte of one. */
static int math_rt_inside_letter(const math_rt_text *text, int64_t at) {
    return at < text->length && ((unsigned char)text->bytes[at] & 0xC0) == 0x80;
}

/* The bytes from `from` to `to`, both in. With `to` below `from` there are
   none. A part that cuts a letter stops the program, so every text stays
   UTF-8. */
math_rt_text *math_rt_text_part(const math_rt_text *text, double from, double to) {
    if (to < from) {
        return math_rt_text_make(0);
    }
    char message[160];
    if (!(from >= 0 && to < (double)text->length) || !math_rt_whole(from) || !math_rt_whole(to)) {
        snprintf(message, sizeof message,
                 "the part %g to %g is out of range of a text of %lld bytes", from, to,
                 (long long)text->length);
        math_rt_stop(message);
    }
    int64_t start = (int64_t)from;
    int64_t end = (int64_t)to + 1;
    if (math_rt_inside_letter(text, start) || math_rt_inside_letter(text, end)) {
        snprintf(message, sizeof message, "the part %g to %g of a text cuts a letter", from, to);
        math_rt_stop(message);
    }
    return math_rt_text_new(text->bytes + start, end - start);
}

/* The text of the letter with the number `code`, in UTF-8. */
math_rt_text *math_rt_text_letter(double code) {
    if (!(code >= 0 && code <= 0x10FFFF) || !math_rt_whole(code) ||
        (code >= 0xD800 && code <= 0xDFFF)) {
        char message[96];
        snprintf(message, sizeof message, "%g is the number of no letter", code);
        math_rt_stop(message);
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
    return math_rt_text_new(bytes, length);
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

/* Every byte of stdin that is left. A fault of the read ends it like the
   end of the input does. */
math_rt_text *math_rt_read_input(void) {
    fflush(stdout);
    math_rt_bytes content = {NULL, 0, 0};
    math_rt_read_all(stdin, &content);
    math_rt_text *text = math_rt_text_new(content.bytes, (int64_t)content.length);
    free(content.bytes);
    return text;
}

/* The arguments the C `main` got. The first word is the path of the
   program, and `skipped` more words in front are no arguments of it, like
   the number of the test in a program of tests. */
static int64_t math_rt_argc = 0;
static char **math_rt_argv = NULL;
static int64_t math_rt_skipped = 0;

void math_rt_keep_args(int64_t argc, char **argv, int64_t skip) {
    math_rt_argc = argc;
    math_rt_argv = argv;
    math_rt_skipped = skip;
}

/* The arguments of the program, each a text. */
math_rt_list *math_rt_args(void) {
    math_rt_list *args = math_rt_texts();
    for (int64_t at = 1 + math_rt_skipped; at < math_rt_argc; at++) {
        math_rt_add_text(args, math_rt_argv[at], (int64_t)strlen(math_rt_argv[at]));
    }
    return args;
}

/* Ends the program with an exit code. What it printed comes out first. */
void math_rt_exit(int64_t code) {
    exit((int)code);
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
