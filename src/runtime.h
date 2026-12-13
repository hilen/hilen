/* The types and the functions of the C runtime of Math. The code of a
   program calls these functions, and the C that `math c` writes includes
   this file, so both name the same types. */

#ifndef MATH_RUNTIME_H
#define MATH_RUNTIME_H

#include <stddef.h>
#include <stdint.h>

/* The C of a program writes the heads of `import C` itself. They say how
   Math calls these functions, which can differ from the headers of C, so
   the C compiler is not asked to compare. */
#if defined(__clang__)
#pragma clang diagnostic ignored "-Wincompatible-library-redeclaration"
#pragma clang diagnostic ignored "-Wbuiltin-requires-header"
#elif defined(__GNUC__)
#pragma GCC diagnostic ignored "-Wbuiltin-declaration-mismatch"
#endif

typedef struct {
    int64_t length;
    /* How many bytes fit in front of the 0 byte, which `+=` fills. */
    int64_t room;
    char bytes[];
} math_rt_text;

typedef void (*math_rt_each)(void *);
typedef uint64_t (*math_rt_key_hash)(const void *);
typedef int64_t (*math_rt_key_same)(const void *, const void *);

typedef struct {
    /* The bytes of an element, or of a value of a dictionary. */
    int64_t size;
    /* The bytes of a key. 0 for an array. */
    int64_t key_size;
    /* Where the value stands in the slot of its key, and the bytes of a
       slot. The bytes of an element for an array. */
    int64_t value_at;
    int64_t slot;
    /* Copy the lists and texts inside 1 element or value where it stands,
       and drop them. NULL when an element holds none. */
    math_rt_each clone;
    math_rt_each release;
    /* The same for a key, then the hash of a key and the compare of 2. */
    math_rt_each key_clone;
    math_rt_each key_release;
    math_rt_key_hash key_hash;
    math_rt_key_same key_same;
} math_rt_type;

typedef struct {
    /* The elements, or the keys of a dictionary. */
    int64_t count;
    /* The elements there is room for, or the slots of a dictionary. */
    int64_t room;
    /* An array: room elements. A dictionary: a byte of state for each
       slot, as many bytes more as fill 8, then the slots, each a key and
       its value. */
    unsigned char data[];
} math_rt_list;

typedef struct {
    /* The code, which takes the value itself first. */
    void *code;
    /* Drops the copies. NULL when none of them holds a list, a text or a
       function. */
    math_rt_each drop;
    /* The bytes of the copies. */
    int64_t size;
    /* Copies the copies where they stand. NULL when none of them holds a
       list, a text or a function. */
    math_rt_each clone;
} math_rt_closure_type;

typedef struct {
    const math_rt_closure_type *type;
    unsigned char copies[];
} math_rt_closure;

/* A heap: the value of 1 owner in a block of its own. When the owner
   drops it, the lists inside the value are dropped and `live` becomes 0.
   The block stays until the last `Weak` that points to it goes, so a
   `Weak` always reads a block, which tells whether its value is there.
   `busy` counts the code that works inside the value, and `moved` says a
   changing method holds the value. The code generator reads these fields
   by their places, so their order stays. */

typedef struct {
    int64_t weak;
    uint8_t live;
    uint8_t moved;
    uint16_t busy;
    /* The bytes of the value. */
    uint32_t size;
    unsigned char value[];
} math_rt_heap;

/* The function the compiler makes for `sorted_by`: it gives 2 elements to
   a function value of the program and says if the first goes in front. */
typedef int64_t (*math_rt_less)(const void *, const void *, const void *);

void math_rt_write_text(const char *text);
void math_rt_write_real(double value);
void math_rt_print_real(double value);
void math_rt_write_single(double value);
void math_rt_fail(const char *message);
void math_rt_write_whole(uint64_t low, uint64_t high, int64_t is_signed);
double math_rt_rest(double value, double by);
int64_t math_rt_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits, const char *message);
void math_rt_wide_sign(int64_t op, int64_t is_signed, const uint64_t *left, const uint64_t *right, uint64_t *out, const char *message);
void math_rt_wide_shift(int64_t up, int64_t is_signed, const uint64_t *value, uint64_t by, uint64_t *out);
double math_rt_wide_to_real(uint64_t low, uint64_t high, int64_t is_signed);
void math_rt_real_to_wide(double value, int64_t is_signed, uint64_t *out, const char *message);
math_rt_text *math_rt_text_new(const char *bytes, int64_t length);
math_rt_text *math_rt_text_of_c(const char *bytes);
math_rt_text *math_rt_text_clone(const math_rt_text *text);
void math_rt_text_release(math_rt_text *text);
void math_rt_begin(void);
math_rt_text *math_rt_end(void);
void math_rt_pause(void);
void math_rt_resume(void);
void math_rt_error_begin(void);
void math_rt_error_end(void);
void math_rt_expect_failed(void);
int64_t math_rt_test_pick(int64_t count, int64_t argc, char **argv);
math_rt_text *math_rt_env(const math_rt_text *name);
math_rt_text *math_rt_read_line(void);
void math_rt_write_string(const math_rt_text *text);
void math_rt_write_quoted(const math_rt_text *text);
void math_rt_fail_text(const math_rt_text *text);
void math_rt_release(math_rt_list *list, const math_rt_type *type);
math_rt_list *math_rt_list_clone(const math_rt_list *list, const math_rt_type *type);
int64_t math_rt_count(const math_rt_list *list);
math_rt_list *math_rt_array_new(int64_t count, const math_rt_type *type);
int64_t math_rt_real_index(double index);
void *math_rt_at(const math_rt_list *list, int64_t index, const math_rt_type *type);
void *math_rt_push(math_rt_list **place, const math_rt_type *type);
void math_rt_reserve(math_rt_list **place, int64_t more, const math_rt_type *type);
void math_rt_shrink_to_fit(math_rt_list **place, const math_rt_type *type);
math_rt_list *math_rt_join(const math_rt_list *first, const math_rt_list *second, const math_rt_type *type);
uint64_t math_rt_mix_real(uint64_t hash, double real);
uint64_t math_rt_mix_text(uint64_t hash, const math_rt_text *text);
int64_t math_rt_same_real(double first, double second);
uint64_t math_rt_mix_bits(uint64_t hash, uint64_t bits);
int64_t math_rt_same_bits(uint64_t first, uint64_t second);
int64_t math_rt_same_text(const math_rt_text *first, const math_rt_text *second);
int64_t math_rt_text_order(const math_rt_text *first, const math_rt_text *second);
math_rt_list *math_rt_dict_new(int64_t count, const math_rt_type *type);
void *math_rt_dict_slot(math_rt_list **place, void *key, const math_rt_type *type);
void math_rt_dict_put(math_rt_list **place, void *key, const void *value, const math_rt_type *type);
void *math_rt_dict_find(const math_rt_list *list, const void *key, const math_rt_type *type);
void *math_rt_dict_at(const math_rt_list *list, const void *key, const math_rt_type *type);
void math_rt_dict_remove(math_rt_list *list, const void *key, const math_rt_type *type);
math_rt_list *math_rt_dict_keys(const math_rt_list *list, const math_rt_type *type);
math_rt_closure *math_rt_closure_new(const math_rt_closure_type *type);
math_rt_closure *math_rt_closure_clone(const math_rt_closure *closure);
void math_rt_closure_release(math_rt_closure *closure);
math_rt_heap *math_rt_heap_new(int64_t size);
void math_rt_heap_drop(math_rt_heap *heap, math_rt_each release);
void math_rt_weak_retain(math_rt_heap *heap);
void math_rt_weak_release(math_rt_heap *heap);
int64_t math_rt_weak_alive(const math_rt_heap *heap);
void math_rt_heap_stop(const math_rt_heap *heap, const char *name);
void math_rt_heap_copied(void);
void math_rt_seed(uint64_t start);
double math_rt_random(void);
double math_rt_clock(void);
void math_rt_sleep(double seconds);
int64_t math_rt_now(void);
int64_t math_rt_zone(int64_t stamp);
int64_t math_rt_local(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute, int64_t second);
void math_rt_remove_at(math_rt_list *list, int64_t index, const math_rt_type *type);
void *math_rt_insert_at(math_rt_list **place, int64_t index, const math_rt_type *type);
void *math_rt_pop(math_rt_list *list, const math_rt_type *type);
void *math_rt_edge(const math_rt_list *list, int64_t last, const math_rt_type *type);
int64_t math_rt_index_of(const math_rt_list *list, const void *value, math_rt_key_same same, const math_rt_type *type);
math_rt_list *math_rt_slice(const math_rt_list *list, int64_t from, int64_t to, const math_rt_type *type);
math_rt_list *math_rt_reversed(const math_rt_list *list, const math_rt_type *type);
math_rt_list *math_rt_sorted(const math_rt_list *list, int64_t kind, const math_rt_type *type);
math_rt_list *math_rt_sorted_by(const math_rt_list *list, math_rt_less less, const void *closure, const math_rt_type *type);
math_rt_text *math_rt_texts_join(const math_rt_list *list, const math_rt_text *separator);
int64_t math_rt_text_count(const math_rt_text *text);
int64_t math_rt_text_empty(const math_rt_text *text);
int64_t math_rt_text_same(const math_rt_text *first, const math_rt_text *second);
math_rt_text *math_rt_text_append_bytes(math_rt_text *text, const char *bytes, int64_t added);
math_rt_text *math_rt_text_append(math_rt_text *text, const math_rt_text *piece);
int64_t math_rt_text_is(const math_rt_text *text, const char *bytes, int64_t length);
math_rt_text *math_rt_text_join(const math_rt_text *first, const math_rt_text *second);
void math_rt_text_number(const math_rt_text *text, unsigned char *out);
math_rt_list *math_rt_text_lines(const math_rt_text *text);
math_rt_list *math_rt_text_words(const math_rt_text *text);
math_rt_list *math_rt_text_split(const math_rt_text *text, const math_rt_text *separator);
math_rt_text *math_rt_text_trim(math_rt_text *text);
int64_t math_rt_text_contains(const math_rt_text *text, const math_rt_text *part);
int64_t math_rt_text_starts_with(const math_rt_text *text, const math_rt_text *part);
int64_t math_rt_text_ends_with(const math_rt_text *text, const math_rt_text *part);
int64_t math_rt_text_size(const math_rt_text *text);
int64_t math_rt_text_byte(const math_rt_text *text, int64_t at);
math_rt_text *math_rt_text_part(const math_rt_text *text, int64_t from, int64_t to);
math_rt_text *math_rt_text_letter(int64_t code);
int64_t math_rt_file_exists(const math_rt_text *path);
int64_t math_rt_folder_exists(const math_rt_text *path);
void math_rt_read_file(const math_rt_text *path, unsigned char *out);
math_rt_text *math_rt_read_input(void);
void math_rt_keep_args(int64_t argc, char **argv, int64_t skip);
math_rt_list *math_rt_args(void);
void math_rt_exit(int64_t code);
void math_rt_write_file(const math_rt_text *path, const math_rt_text *text, unsigned char *out);
void math_rt_append_file(const math_rt_text *path, const math_rt_text *text, unsigned char *out);
void math_rt_remove_file(const math_rt_text *path, unsigned char *out);
void math_rt_copy_file(const math_rt_text *from, const math_rt_text *to, unsigned char *out);
void math_rt_rename(const math_rt_text *from, const math_rt_text *to, unsigned char *out);
void math_rt_make_folder(const math_rt_text *path, unsigned char *out);
void math_rt_remove_folder(const math_rt_text *path, unsigned char *out);
void math_rt_read_folder(const math_rt_text *path, unsigned char *out);

#endif
