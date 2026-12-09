#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void math_rt_write_text(const char *text) {
    fputs(text, stdout);
}

void math_rt_write_real(double value) {
    if (isnan(value)) {
        fputs("nan", stdout);
        return;
    }
    if (isinf(value)) {
        fputs(value > 0 ? "inf" : "-inf", stdout);
        return;
    }
    /* A zero can carry a minus, like the result of -1 * 0. In math a zero
       has no sign, so it prints as 0. */
    if (value == 0) {
        fputs("0", stdout);
        return;
    }
    /* 17 digits always read back as the same double. Fewer are tried first,
       so 0.1 prints as 0.1 and not as 0.10000000000000001. */
    char text[32];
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
    if (exponent < -5 || exponent >= 17) {
        fputs(text, stdout);
        return;
    }
    int decimals = digits - 1 - exponent;
    printf("%.*f", decimals > 0 ? decimals : 0, value);
}

void math_rt_print_real(double value) {
    math_rt_write_real(value);
    putchar('\n');
}

/* Arrays and dictionaries. A value of Math holds the address of a List.
   The List counts the values that use it, and a change of a List that 2
   values use copies it first, so each value acts as its own copy. The
   elements live in their own block, so the address of the List stays
   when the block grows. */

typedef void (*math_rt_each)(double *);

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
    /* Count the arrays inside 1 element or value up or down. NULL when an
       element holds none. */
    math_rt_each retain;
    math_rt_each release;
    /* An array: count elements of width reals. A dictionary: capacity
       slots, each a state, then the key, then the value. */
    double *data;
} math_rt_list;

enum { SLOT_EMPTY = 0, SLOT_FULL = 1, SLOT_GONE = 2 };

/* How many lists are not freed yet. With the variable MATH_LISTS set, a
   program tells it when it ends, so a test can see that every list was
   freed. */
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
    if (list->release != NULL) {
        for (int64_t at = 0; at < math_rt_slots(list); at++) {
            if (math_rt_used(list, at)) {
                list->release(math_rt_value_at(list, at));
            }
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
    copy->count = list->count;
    size_t reals = (size_t)(math_rt_slots(list) * math_rt_slot_width(list));
    memcpy(copy->data, list->data, reals * sizeof(double));
    if (copy->retain != NULL) {
        for (int64_t at = 0; at < math_rt_slots(copy); at++) {
            if (math_rt_used(copy, at)) {
                copy->retain(math_rt_value_at(copy, at));
            }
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

static uint64_t math_rt_hash(const math_rt_list *list, const double *key) {
    uint64_t hash = 0x9e3779b97f4a7c15u;
    for (int64_t at = 0; at < list->key_width; at++) {
        double real = math_rt_plain(key[at]);
        uint64_t bits;
        memcpy(&bits, &real, sizeof bits);
        hash ^= bits + 0x9e3779b97f4a7c15u + (hash << 6) + (hash >> 2);
        hash ^= hash >> 31;
        hash *= 0xbf58476d1ce4e5b9u;
        hash ^= hash >> 29;
    }
    return hash;
}

static int math_rt_same_key(const math_rt_list *list, const double *slot, const double *key) {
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
                               math_rt_each retain, math_rt_each release) {
    int64_t capacity = 8;
    while (capacity < count * 2) {
        capacity *= 2;
    }
    return math_rt_make(key_width, width, capacity, retain, release);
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
   does not have yet is added, with a value of zeros, which holds no
   array. */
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
    list->data[at * math_rt_slot_width(list)] = SLOT_GONE;
    list->count--;
}

/* A new array of the keys of a dictionary. */
math_rt_list *math_rt_dict_keys(const math_rt_list *list) {
    math_rt_list *keys = math_rt_array_new(list->key_width, list->count, NULL, NULL);
    int64_t width = math_rt_slot_width(list);
    int64_t next = 0;
    for (int64_t slot = 0; slot < list->capacity; slot++) {
        const double *from = list->data + slot * width;
        if (from[0] == SLOT_FULL) {
            memcpy(keys->data + next * list->key_width, from + 1,
                   (size_t)list->key_width * sizeof(double));
            next++;
        }
    }
    return keys;
}
