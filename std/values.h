#ifndef HILEN_VALUES_H
#define HILEN_VALUES_H

#include <stdatomic.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "callbacks.h"
#include "complex.hl.h"
#include "core.h"
#include "dictionary.h"
#include "failure.h"
#include "file.h"
#include "memory.h"
#include "number.h"
#include "print.h"
#include "process.h"
#include "random.h"
#include "result.h"
#include "system.h"
#include "text.hl.h"
#include "thread.h"
#include "time.h"

typedef struct HClosure {
    _Atomic size_t refs;
    void (*drop)(struct HClosure*);
} HClosure;

typedef struct HFunction {
    HClosure* state;
    void (*invoke)(HClosure*, void**, void*);
} HFunction;

[[maybe_unused]] static HILEN_CALL int32_t h_less_by(const void* context, const void* left, const void* right) {
    const HFunction* fn = context;
    bool before = false;
    fn->invoke(fn->state, (void*[]){(void*)left, (void*)right}, &before);
    return before;
}

typedef struct HGuard {
    int64_t id;
    _Atomic size_t refs;
} HGuard;

typedef struct HWriter {
    int32_t stream;
    Text* text;
} HWriter;

#define H_OUT ((HWriter){.stream = HILEN_STREAM_OUTPUT})
#define H_ERR ((HWriter){.stream = HILEN_STREAM_ERRORS})

[[maybe_unused]] static _Atomic size_t* h_drop_counter(void) {
    _Atomic size_t* count = hl_alloc(sizeof *count);
    if (!count) hilen_stop("out of memory");
    *count = 1;
    hilen_live++;
    return count;
}

[[maybe_unused]] static HHeap* h_heap(const void* item, size_t size, size_t alignment) {
    if (alignment > sizeof(HHeap)) hilen_stop("unsupported heap alignment");
    if (size > SIZE_MAX - sizeof(HHeap)) hilen_stop("out of memory");
    HHeap* heap = hilen_heap_alloc(sizeof(HHeap) + size);
    __builtin_memcpy(heap + 1, item, size);
    return heap;
}

static inline void* h_heap_place(HHeap* heap, const char* name, bool change, const char* file, int line) {
    if (heap && heap->alive && !heap->changing && !(heap->readers && change)) return heap + 1;
    h_stop(file, line, !heap ? "this `Weak<%s>` is empty"
        : !heap->alive ? "the `%s` of this `Weak` is gone"
        : heap->changing ? "this `%s` is in use by a changing method"
        : "this `%s` is in use by a loop or a call, so it cannot change now", name, 0, 0, 0);
}

#define h_heap_access(heap, name, change) h_heap_place(heap, name, change, __FILE__, __LINE__)

#define h_retain_text Text_retain
#define h_drop_text Text_drop
#define h_text(letters) ((Text){.bytes = letters, .size = sizeof(letters) - 1})

static inline Text h_copy_text(Text value) {
    return Text_clone(value.view);
}

static inline void h_extend(Text* dest, const char* bytes, int64_t size) {
    HStorage* storage = dest->owner;
    if (size == 1 && storage && storage->refs == 1 && dest->bytes == storage->bytes &&
        (uint64_t)dest->size < storage->capacity && dest->size < INT64_MAX) {
        __builtin_memmove(storage->bytes + dest->size, bytes, 1);
        dest->size++;
        storage->bytes[dest->size] = 0;
        return;
    }
    Text_add_assign_bytes(dest, bytes, size);
}

static inline void h_add(Text* dest, Text text) {
    h_extend(dest, text.bytes, text.size);
}

static inline void h_clear_text(Text* dest) {
    HStorage* storage = dest->owner;
    if (storage && storage->capacity <= 65536 && dest->bytes == storage->bytes && storage->refs == 1) {
        dest->size = 0;
        storage->bytes[0] = 0;
        return;
    }
    Text_drop(*dest);
    *dest = h_text("");
}

static inline Text h_join(Text first, Text second) {
    return Text_add(first.view, second.view);
}

[[maybe_unused]] static void h_bytes(const char* bytes, size_t count, HWriter stream) {
    if (!count) return;
    if (stream.stream) hl_write(stream.stream, bytes, count);
    else h_extend(stream.text, bytes, count);
}

[[maybe_unused]] static void h_char(char c, HWriter stream) {
    if (stream.stream) hl_write(stream.stream, &c, 1);
    else h_extend(stream.text, &c, 1);
}

[[maybe_unused]] static void h_string(const char* s, HWriter stream) {
    if (stream.stream) hl_write(stream.stream, s, __builtin_strlen(s));
    else h_extend(stream.text, s, __builtin_strlen(s));
}

static inline int h_compare(Text a, Text b) {
    if (a.view.length != b.view.length) return 1;
    if (!a.view.length) return 0;
    return __builtin_memcmp(a.view.bytes, b.view.bytes, (size_t)a.view.length) != 0;
}

static inline int h_order(Text a, Text b) {
    return Text_compare(a.view, b.view);
}

static inline int64_t h_count(Text text) {
    return Text_count(text.view);
}

static inline Text h_share(Text text, TextView part) {
    Text_retain(text);
    return (Text){.view = part, .owner = text.owner};
}

static inline Text h_Text_part_at(Text text, int64_t start, int64_t end, const char* file, int line) {
    if (end < start) return (Text){0};
    return h_share(text, Text_range(text.view, start, end, file, line));
}

#define h_byte(text, index) Text_byte_at((text).view, index, __FILE__, __LINE__)
#define h_Text_part_view(text, start, end) h_Text_part_at(text, start, end, __FILE__, __LINE__)

static inline bool h_starts_with(Text text, Text part) {
    return Text_starts_with(text.view, part.view);
}

static inline bool h_ends_with(Text text, Text part) {
    return Text_ends_with(text.view, part.view);
}

static inline void h_append_reserved(Text* dest, Text part) {
    if (!part.size) return;
    HStorage* storage = dest->owner;
    if (storage && storage->refs == 1 && dest->bytes == storage->bytes &&
        part.size <= INT64_MAX - dest->size && (uint64_t)(dest->size + part.size) <= storage->capacity) {
        __builtin_memmove(storage->bytes + dest->size, part.bytes, (size_t)part.size);
        dest->size += part.size;
        storage->bytes[dest->size] = 0;
    } else {
        Text_add_assign(dest, part.view);
    }
}

static inline int64_t h_skip_ascii(const Array* bytes, int64_t at) {
    if (at < 0 || at >= bytes->count) return bytes->count;
    const uint8_t* data = bytes->data;
    while (bytes->count - at >= 8) {
        uint64_t word = 0;
        __builtin_memcpy(&word, data + at, sizeof word);
        if (word & UINT64_C(0x8080808080808080)) break;
        at += 8;
    }
    while (at < bytes->count && data[at] < 128) at++;
    return at;
}

static inline Text h_ascii_case(Text text, bool upper) {
    return Text_ascii_case(text.view, upper);
}

static inline Text h_with_capacity(Text text, int64_t capacity) {
    if (capacity < text.size) hilen_stop("text too large");
    Text result = Text_with_length(capacity);
    if (text.size) __builtin_memcpy((char*)result.bytes, text.bytes, (size_t)text.size);
    result.size = text.size;
    if (capacity > text.size) result.owner->bytes[text.size] = 0;
    return result;
}

static inline int64_t h_find_bytes(Text text, Text part, int64_t at) {
    return hilen_match(text.view, part.view, at);
}

static inline bool h_matches_at(Text text, Text part, int64_t at) {
    return at >= 0 && at <= text.size - part.size &&
        (!part.size || !__builtin_memcmp(text.bytes + at, part.bytes, (size_t)part.size));
}

[[maybe_unused]] static void h_quote(HWriter stream, Text text) {
    char buffer[256] = {0};
    size_t used = 0;
    buffer[used] = '"';
    used++;
    for (int64_t i = 0; i < text.size; i++) {
        char c = text.bytes[i];
        if (c == '\n' || c == '\t' || c == '"' || c == '\\' || c == '{') {
            buffer[used] = '\\';
            used++;
            if (c == '\n') c = 'n';
            if (c == '\t') c = 't';
        }
        buffer[used] = c;
        used++;
        if (used >= sizeof buffer - 1) {
            h_bytes(buffer, used, stream);
            used = 0;
        }
    }
    buffer[used] = '"';
    used++;
    h_bytes(buffer, used, stream);
}

[[maybe_unused]] static void h_whole(HWriter stream, unsigned __int128 value, bool negative) {
    char digits[40] = {0};
    if (negative) h_char('-', stream);
    unsigned __int128 magnitude = negative ? -value : value;
    size_t count = hl_wide_digits(digits + sizeof digits, &magnitude);
    h_bytes(digits + sizeof digits - count, count, stream);
}

[[maybe_unused]] static void h_real(HWriter stream, double value, bool single) {
    hilen_print_begin();
    if (single) hilen_print_float(value);
    else hilen_print_double(value);
    Text text = hilen_print_end();
    h_bytes(text.view.bytes, text.view.length, stream);
    Text_drop(text);
}

static inline void h_retain_list(Array* list) {
    if (list) list->refs++;
}

/* A slice holds the list it is a part of, and a dictionary its index. */
[[maybe_unused]] static void h_drop_list(Array* list) {
    while (list && !--list->refs) {
        Array* owner = list->owner;
        hilen_live--;
        if (!owner || list->capacity) {
            hl_free(owner);
            Array_free_storage(list);
            owner = NULL;
        }
        hl_free(list);
        list = owner;
    }
}

[[maybe_unused]] static void h_drop_texts(Array* list) {
    while (list && !--list->refs) {
        Array* owner = list->owner;
        hilen_live--;
        if (!owner) {
            for (int64_t i = 0; i < list->count; i++) h_drop_text(((Text*)list->data)[i]);
            Array_free_storage(list);
        }
        hl_free(list);
        list = owner;
    }
}

static inline void h_heap_increment(uint32_t* count) {
    if (*count == UINT32_MAX) hilen_stop("too many heap references");
    ++*count;
}

static inline void h_retain_heap(HHeap* heap) {
    if (heap) h_heap_increment(&heap->strong);
}

static inline void h_retain_weak(HHeap* heap) {
    if (heap) h_heap_increment(&heap->weak);
}

static inline void h_drop_weak(HHeap* heap) {
    if (heap && !--heap->weak) hilen_heap_free(heap);
}

static inline void h_retain_function(HFunction function) {
    if (function.state) function.state->refs++;
}

static inline void h_drop_function(HFunction function) {
    if (function.state && !--function.state->refs) function.state->drop(function.state);
}

/* Writes parts into a text by the codes that hilen_print_parts takes. */
[[maybe_unused]] static Text h_format(const char* format, const HilenPart* parts) {
    Text out = {0};
    HWriter to = {.text = &out};
    for (const char* at; (at = __builtin_strchr(format, '%')); format = at + 2) {
        h_bytes(format, (size_t)(at - format), to);
        if (at[1] == '%') {
            h_char('%', to);
            continue;
        }
        HilenPart part = *parts++;
        switch (at[1]) {
        case 't': h_bytes(part.text.bytes, (size_t)part.text.length, to); break;
        case 'd': h_whole(to, (unsigned __int128)(__int128)part.whole, part.whole < 0); break;
        case 'u': h_whole(to, part.natural, false); break;
        case 'D': h_whole(to, (unsigned __int128)part.wide, part.wide < 0); break;
        case 'U': h_whole(to, part.wide_natural, false); break;
        case 'f': h_real(to, part.real, false); break;
        case 'F': h_real(to, part.real, true); break;
        case 'b': h_string(part.truth ? "true" : "false", to); break;
        default: hilen_stop("a format has an unknown code");
        }
    }
    h_string(format, to);
    return out;
}

/* The pair that a key was found at. */
static inline void* h_pair_at(void* pair, const char* file, int line) {
    if (!pair) h_stop(file, line, "the dictionary has no such key", "", 0, 0, 0);
    return pair;
}

#define h_found(pair) ((typeof(pair))h_pair_at(pair, __FILE__, __LINE__))
#define h_inside(type, heap, name, change) ((type*)h_heap_place(heap, name, change, __FILE__, __LINE__))

[[maybe_unused]] static Array* h_array(void) {
    Array* a = hl_alloc_zero(1, sizeof *a);
    if (!a) hilen_stop("out of memory");
    a->refs = 1;
    hilen_live++;
    return a;
}

#define h_check_index(index, count) h_index(index, count, __FILE__, __LINE__)
#define h_item(type, array, index) (*(type*)h_slot(array, index, sizeof(type), __FILE__, __LINE__))

static inline void* h_slot(Array* array, int64_t index, size_t width, const char* file, int line) {
    return Array_slot(array, h_index(index, array->count, file, line), width);
}

[[maybe_unused]] static void h_reserve_at(Array* array, int64_t count, size_t width, const char* file, int line) {
    if (count < 0) {
        h_stop(file, line, "`reserve` takes a count from 0 on, not %d", "", count, 0, 0);
    }
    if (count > array->capacity) Array_resize(array, count, width);
}

[[maybe_unused]] static Array* h_Array_slice_at(Array* base, int64_t first, int64_t last, size_t width, const char* file, int line) {
    Array range = Array_range(base, first, last, width, file, line);
    Array* view = h_array();
    if (range.count) {
        view->owner = base->owner ? base->owner : base;
        view->owner->refs++;
        view->data = range.data;
        view->count = range.count;
    }
    return view;
}

#define h_reserve(array, count, width) h_reserve_at(array, count, width, __FILE__, __LINE__)
#define h_Array_slice_view(array, first, last, width) h_Array_slice_at(array, first, last, width, __FILE__, __LINE__)

#define h_list(type, ...) h_list_of((type[]){__VA_ARGS__}, sizeof((type[]){__VA_ARGS__}) / sizeof(type), sizeof(type))
#define h_push(type, array, ...) h_append(array, (type[]){__VA_ARGS__}, sizeof(type))

#define h_append Array_push

[[maybe_unused]] static void h_release_failure(void* context) {
    HFunction* fn = context;
    if (fn->state && !--fn->state->refs) fn->state->drop(fn->state);
    hl_free(fn);
}

[[maybe_unused]] static void h_invoke_failure(void* context, const char* message, size_t size) {
    HFunction* fn = context;
    Text text = {.bytes = message, .size = size};
    fn->invoke(fn->state, (void*[]){&text}, NULL);
}

[[maybe_unused]] static void h_register_failure(HFunction fn) {
    HFunction* saved = hl_alloc(sizeof *saved);
    if (!saved) hilen_stop("out of memory");
    if (fn.state) fn.state->refs++;
    *saved = fn;
    hilen_set_failure_handler((HilenFailureHandler){saved, h_invoke_failure, h_release_failure});
}

static inline TextView h_view(Text text) {
    return hilen_view(text.bytes, text.size);
}

typedef struct HKeyPosition {
    Text key;
    int64_t index;
} HKeyPosition;

static const hilen_type h_position_type = {
    .size = sizeof(int64_t),
    .key_size = sizeof(Text),
    .value_offset = offsetof(HKeyPosition, index),
    .slot = sizeof(HKeyPosition),
    .key_hash = Text_hash_callback,
    .key_same = Text_same_callback,
};

[[maybe_unused]] static int64_t* h_text_order(Array* map, size_t width) {
    if (!map->count) return NULL;
    int64_t* order = hl_alloc(map->count * sizeof *order);
    if (!order) hilen_stop("out of memory");
    Dictionary positions = Dictionary_new(map->count, &h_position_type);
    for (int64_t i = 0; i < map->count; i++) {
        const Text* name = (const Text*)((const char*)map->data + i * width);
        Text key = {.view = h_view(*name)};
        Dictionary_put(&positions, &key, &i, &h_position_type);
    }
    Array keys = Dictionary_keys(&positions, &h_position_type);
    for (int64_t i = 0; i < keys.count; i++) {
        Text* key = &((Text*)keys.data)[i];
        order[i] = *(int64_t*)Dictionary_index(&positions, key, &h_position_type);
    }
    Array_drop(keys, &(hilen_type){.size = sizeof(Text)});
    Dictionary_drop(positions, &h_position_type);
    return order;
}

static inline Array* h_take_array(Array list) {
    Array* result = h_array();
    result->data = list.data;
    result->capacity = list.capacity;
    result->count = list.count;
    return result;
}

static inline Text h_trim(Text text) {
    return h_share(text, Text_trim_view(h_view(text)));
}

[[maybe_unused]] static Array* h_share_texts(Array views, Text text) {
    Text* parts = views.data;
    for (int64_t i = 0; i < views.count; i++) parts[i] = h_share(text, parts[i].view);
    return h_take_array(views);
}

[[maybe_unused]] static Text h_join_path(Text folder, Text name) {
    Text result = {0};
    if (folder.size && (!name.size || name.bytes[0] != '/')) {
        h_extend(&result, folder.bytes, folder.size);
        if (name.size && folder.bytes[folder.size - 1] != '/') h_extend(&result, "/", 1);
    }
    h_extend(&result, name.bytes, name.size);
    return result;
}

[[maybe_unused]] static Result_Captured h_run(Text program, Array* args, Text folder, Array variables, Text invalid, bool collect) {
    Result_Captured result = invalid.view.bytes
        ? (Result_Captured){.tag = RESULT_ERR, .as.Err = {invalid}}
        : Captured_execute(h_view(program), args, h_view(folder), &variables, collect);
    for (int64_t i = 0; i < variables.count; i++) Text_drop(((Text*)variables.data)[i]);
    Array_drop(variables, &(hilen_type){.size = sizeof(Text)});
    return result;
}

static inline double h_complex_abs(_Complex double z) {
    return __builtin_hypot(__builtin_creal(z), __builtin_cimag(z));
}

static inline double h_complex_arg(_Complex double z) {
    return __builtin_atan2(__builtin_cimag(z), __builtin_creal(z));
}

static inline _Complex double h_complex_log(_Complex double z) {
    return __builtin_complex(__builtin_log(h_complex_abs(z)), h_complex_arg(z));
}

static inline _Complex double h_complex_exp(_Complex double z) {
    double size = __builtin_exp(__builtin_creal(z));
    // Keep the compiler from combining these calls into a host sincos import.
    volatile double angle = __builtin_cimag(z);
    return __builtin_complex(size * __builtin_cos(angle), size * __builtin_sin(angle));
}

static inline _Complex double h_complex_mul(_Complex double x, _Complex double y) {
    double a = __builtin_creal(x), b = __builtin_cimag(x);
    double c = __builtin_creal(y), d = __builtin_cimag(y);
    return __builtin_complex(a*c - b*d, a*d + b*c);
}

static inline _Complex double h_complex_div(_Complex double x, _Complex double y) {
    double a = __builtin_creal(x), b = __builtin_cimag(x);
    double c = __builtin_creal(y), d = __builtin_cimag(y);
    if (__builtin_fabs(c) >= __builtin_fabs(d)) {
        double t = d / c, scale = 1 + t*t;
        return __builtin_complex((a/c + b/c*t) / scale, (b/c - a/c*t) / scale);
    }
    double t = c / d, scale = 1 + t*t;
    return __builtin_complex((a/d*t + b/d) / scale, (b/d*t - a/d) / scale);
}

[[maybe_unused]] static _Complex double h_power_complex(_Complex double base, _Complex double exponent) {
    double r = __builtin_creal(exponent);
    if (__builtin_cimag(exponent) == 0 && __builtin_isfinite(r) && r == __builtin_floor(r)) {
        _Complex double result = 1;
        double n = __builtin_fabs(r);
        while (n > 0) {
            if (__builtin_fmod(n, 2) != 0) result *= base;
            n = __builtin_floor(n / 2);
            if (n > 0) base *= base;
        }
        return r < 0 ? 1 / result : result;
    }
    if (__builtin_cabs(base) == 0 && r > 0) return 0;
    return __builtin_cexp(__builtin_clog(base) * exponent);
}

[[maybe_unused]] static _Complex double h_portable_power_complex(_Complex double base, _Complex double exponent) {
    double r = __builtin_creal(exponent);
    if (__builtin_cimag(exponent) == 0 && __builtin_isfinite(r) && r == __builtin_floor(r)) {
        _Complex double result = 1;
        double n = __builtin_fabs(r);
        while (n > 0) {
            if (__builtin_fmod(n, 2) != 0) result = h_complex_mul(result, base);
            n = __builtin_floor(n / 2);
            if (n > 0) base = h_complex_mul(base, base);
        }
        return r < 0 ? h_complex_div(1, result) : result;
    }
    if (h_complex_abs(base) == 0 && r > 0) return 0;
    return h_complex_exp(h_complex_mul(h_complex_log(base), exponent));
}

[[maybe_unused]] static HGuard* h_guard(int64_t owner, bool wait) {
    int64_t id = hilen_guard(owner, wait, true);
    if (!id) return NULL;
    HGuard* guard = hl_alloc(sizeof *guard);
    if (!guard) hilen_stop("out of memory");
    guard->id = id;
    guard->refs = 1;
    return guard;
}

[[maybe_unused]] static Array* h_list_of(const void* items, size_t count, size_t width) {
    Array* list = h_array();
    h_reserve(list, (int64_t)count, width);
    __builtin_memcpy(list->data, items, count * width);
    list->count = (int64_t)count;
    return list;
}

static inline Array* h_copy_plain(const Array* list, size_t width) {
    if (!list) return nullptr;
    if (list->data) hilen_clones++;
    return list->count ? h_list_of(list->data, (size_t)list->count, width) : h_array();
}

/* The places of the keys of a dictionary by their hash. The pairs stay in the
   order they came in. A compiled library can change the pairs without the
   index, so the index keeps the bytes of the last key it knows. */
typedef struct HIndex {
    int64_t count;
    size_t mask;
    unsigned char last[16];
    uint32_t slots[];
} HIndex;

typedef uint64_t (*HHash)(const void* key);
typedef bool (*HSame)(const void* key, const void* other);

static inline bool h_index_knows(const HIndex* index, const Array* map, size_t width, size_t key_size) {
    if (!index || index->count > map->count) return false;
    if (!index->count) return true;
    size_t size = key_size < sizeof index->last ? key_size : sizeof index->last;
    return !__builtin_memcmp(index->last, (const char*)map->data + (index->count - 1) * width, size);
}

static inline void h_reset_index(Array* map, size_t slots) {
    hl_free(map->owner);
    HIndex* index = hl_alloc_zero(1, sizeof *index + slots * sizeof index->slots[0]);
    if (!index) hilen_stop("out of memory");
    index->mask = slots - 1;
    map->owner = (Array*)index;
}

static inline void h_clear_index(Array* map) {
    HIndex* index = (HIndex*)map->owner;
    if (!index) return;
    index->count = 0;
    __builtin_memset(index->slots, 0, (index->mask + 1) * sizeof index->slots[0]);
}

static inline void h_commit_index(Array* map, size_t width, size_t key_size) {
    HIndex* index = (HIndex*)map->owner;
    index->count = map->count;
    size_t size = key_size < sizeof index->last ? key_size : sizeof index->last;
    __builtin_memcpy(index->last, (const char*)map->data + (map->count - 1) * width, size);
}

[[maybe_unused]] static HIndex* h_index_pairs(Array* map, size_t width, size_t key_size, HHash hash) {
    HIndex* index = (HIndex*)map->owner;
    if (!h_index_knows(index, map, width, key_size) || (size_t)map->count * 4 > (index->mask + 1) * 3) {
        size_t slots = 32;
        while (slots < (size_t)map->count * 2) slots *= 2;
        hl_free(index);
        index = hl_alloc_zero(1, sizeof *index + slots * sizeof index->slots[0]);
        if (!index) hilen_stop("out of memory");
        index->mask = slots - 1;
        map->owner = (Array*)index;
    }
    if (index->count == map->count) return index;
    for (; index->count < map->count; index->count++) {
        size_t at = hash((const char*)map->data + index->count * width) & index->mask;
        while (index->slots[at]) at = (at + 1) & index->mask;
        index->slots[at] = (uint32_t)index->count + 1;
    }
    size_t size = key_size < sizeof index->last ? key_size : sizeof index->last;
    __builtin_memcpy(index->last, (const char*)map->data + (index->count - 1) * width, size);
    return index;
}

static inline void* h_find_pair(Array* map, const void* key, size_t width, size_t key_size, HHash hash, HSame same) {
    if (map->count <= 8 || map->count >= INT32_MAX) {
        for (int64_t i = 0; i < map->count; i++) {
            void* pair = (char*)map->data + i * width;
            if (same(pair, key)) return pair;
        }
        return NULL;
    }
    const HIndex* index = h_index_pairs(map, width, key_size, hash);
    for (size_t at = hash(key) & index->mask; index->slots[at]; at = (at + 1) & index->mask) {
        void* pair = (char*)map->data + (index->slots[at] - 1) * width;
        if (same(pair, key)) return pair;
    }
    return NULL;
}

static inline uint64_t h_hash_bits(uint64_t bits) {
    bits = (bits ^ bits >> 30) * 0xbf58476d1ce4e5b9u;
    bits = (bits ^ bits >> 27) * 0x94d049bb133111ebu;
    return bits ^ bits >> 31;
}

static inline uint64_t h_text_seed(const Text* text) {
    uint64_t hash = 0x9e3779b97f4a7c15u ^ text->size;
    size_t i = 0;
    for (; i + 8 <= text->size; i += 8) {
        uint64_t part = 0;
        __builtin_memcpy(&part, text->bytes + i, 8);
        hash = (hash ^ part) * 0xbf58476d1ce4e5b9u;
        hash ^= hash >> 29;
    }
    for (; i < text->size; i++) hash = (hash ^ (unsigned char)text->bytes[i]) * 0x100000001b3u;
    return hash;
}

[[maybe_unused]] static uint64_t h_hash_text(const void* key) {
    return h_hash_bits(h_text_seed(key));
}

[[maybe_unused]] static bool h_same_text(const void* key, const void* other) {
    const Text* one = key;
    const Text* two = other;
    return one->size == two->size && (!one->size || !__builtin_memcmp(one->bytes, two->bytes, one->size));
}

[[maybe_unused]] static Text h_letter_at(int64_t code, const char* file, int line) {
    if (code < 0 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
        h_stop(file, line, "%d is the number of no letter", "", code, 0, 0);
    }
    return hilen_letter(code);
}

[[maybe_unused]] static Time h_time_at(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute, int64_t second, const char* file, int line) {
    int64_t parts[6] = {year, month, day, hour, minute, second};
    for (size_t i = 0; i < 6; i++) {
        if (parts[i] < INT32_MIN + INT64_C(1900) || parts[i] > INT32_MAX) {
            h_stop(file, line, "the part %d of a time is too big", "", parts[i], 0, 0);
        }
    }
    return hilen_time(year, month, day, hour, minute, second);
}

static inline void h_task_wait_at(int64_t task, void* output, int32_t interruptible, const char* file, int line) {
    HTaskResult result = hilen_task_result(task, output, interruptible);
    if (result == H_TASK_CANCELLED) h_stop(file, line, "cancelled task has no result", "", 0, 0, 0);
    if (result == H_TASK_TAKEN) h_stop(file, line, "task result was already taken", "", 0, 0, 0);
}

static inline void h_refuse_null_at(const void* address, const char* function, const char* file, int line) {
    if (!address) h_stop(file, line, "the C function `%s` gave NULL, and its head has no `?` for it", function, 0, 0, 0);
}

#define h_letter(code) h_letter_at(code, __FILE__, __LINE__)
#define h_time(...) h_time_at(__VA_ARGS__, __FILE__, __LINE__)
#define h_task_wait(task, output, interruptible) h_task_wait_at(task, output, interruptible, __FILE__, __LINE__)
#define h_refuse_null(address, function) h_refuse_null_at(address, function, __FILE__, __LINE__)

typedef struct HJson {
    Text input;
    Text error;
    Array path;
    Text out;
    size_t at;
    unsigned depth;
    bool pretty;
    const char* file;
    int line;
} HJson;

static inline void j_put(HJson* j, const char* s) {
    h_extend(&j->out, s, __builtin_strlen(s));
}

[[maybe_unused]] static void j_line(HJson* j) {
    if (!j->pretty) return;
    j_put(j, "\n");
    for (unsigned i = 0; i < j->depth; ++i) j_put(j, "  ");
}

[[maybe_unused]] static void j_item(HJson* j, bool* first) {
    if (!*first) j_put(j, ",");
    j_line(j);
    *first = false;
}

[[maybe_unused]] static void j_open(HJson* j, const char* op) {
    if (++j->depth > 512) h_stop(j->file, j->line, "JSON nesting too deep", "", 0, 0, 0);
    j_put(j, op);
}

[[maybe_unused]] static void j_close(HJson* j, const char* op, bool first) {
    --j->depth;
    if (!first) j_line(j);
    j_put(j, op);
}

[[maybe_unused]] static void j_key(HJson* j, const char* key) {
    j_put(j, "\"");
    j_put(j, key);
    j_put(j, j->pretty ? "\": " : "\":");
}

[[maybe_unused]] static void j_quoted(HJson* j, Text text) {
    j_put(j, "\"");
    size_t start = 0;
    for (size_t i = 0; i < text.size; ++i) {
        unsigned char c = text.bytes[i];
        if (c >= 32 && c != '"' && c != '\\') continue;
        h_extend(&j->out, text.bytes + start, i - start);
        start = i + 1;
        switch (c) {
            case '"': j_put(j, "\\\""); break;
            case '\\': j_put(j, "\\\\"); break;
            case '\n': j_put(j, "\\n"); break;
            case '\t': j_put(j, "\\t"); break;
            case '\r': j_put(j, "\\r"); break;
            case '\b': j_put(j, "\\b"); break;
            case '\f': j_put(j, "\\f"); break;
            default: {
                char hex[7] = {'\\', 'u', '0', '0', "0123456789abcdef"[c >> 4], "0123456789abcdef"[c & 15], 0};
                j_put(j, hex);
            }
        }
    }
    if (start < text.size) h_extend(&j->out, text.bytes + start, text.size - start);
    j_put(j, "\"");
}

typedef struct HJsonStep {
    const char* field;
    int64_t index;
} HJsonStep;

[[maybe_unused]] static void j_field(HJson* j, const char* name) {
    h_push(HJsonStep, &j->path, {.field = name});
}

[[maybe_unused]] static void j_index(HJson* j, int64_t i) {
    h_push(HJsonStep, &j->path, {.index = i});
}

static void j_write_path(const HJson* j, HWriter out) {
    const HJsonStep* steps = j->path.data;
    for (int64_t i = 0; i < j->path.count; i++) {
        if (steps[i].field) {
            if (i) h_char('.', out);
            h_string(steps[i].field, out);
        } else {
            h_char('[', out);
            h_whole(out, steps[i].index, false);
            h_char(']', out);
        }
    }
}

[[maybe_unused]] static void j_real_error(HJson* j, double number) {
    Text why = {0};
    HWriter out = {.text = &why};
    h_string("json cannot write ", out);
    h_string(number != number ? "nan" : number > 0 ? "inf" : "-inf", out);
    if (j->path.count) {
        h_string(", at ", out);
        j_write_path(j, out);
    }
    h_stop(j->file, j->line, "%s", why.bytes, 0, 0, 0);
}

/* Each %s of message writes name and each %t writes the found text. */
[[maybe_unused]] static bool j_error(HJson* j, const char* message, const char* name, const char* found, size_t size) {
    if (j->error.size) return false;
    size_t line = 1, col = 1;
    for (size_t i = 0; i < j->at; ++i) {
        unsigned char c = j->input.bytes[i];
        if (c == '\n') { ++line; col = 1; }
        else if ((c & 192) != 128) ++col;
    }
    HWriter error = {.text = &j->error};
    if (j->path.count) {
        j_write_path(j, error);
        h_string(" at ", error);
    }
    h_whole(error, line, false);
    h_char(':', error);
    h_whole(error, col, false);
    h_string(": ", error);
    for (const char* mark; (mark = __builtin_strchr(message, '%')); message = mark + 2) {
        h_bytes(message, (size_t)(mark - message), error);
        if (mark[1] == 's') h_string(name, error);
        else h_bytes(found, size, error);
    }
    h_string(message, error);
    return false;
}

[[maybe_unused]] static bool j_expected(HJson* j, const char* what) {
    if (j->at == j->input.size) return j_error(j, "expected %s, found the end of the text", what, "", 0);
    size_t end = j->at + 1;
    while (end < j->input.size && (j->input.bytes[end] & 192) == 128) ++end;
    return j_error(j, "expected %s, found \"%t\"", what, j->input.bytes + j->at, end - j->at);
}

static inline unsigned char j_peek(HJson* j) {
    return j->at < j->input.size ? j->input.bytes[j->at] : 0;
}

static inline void j_space(HJson* j) {
    while (j->at < j->input.size) {
        unsigned char c = j->input.bytes[j->at];
        if (c != ' ' && c != '\t' && c != '\r' && c != '\n') break;
        ++j->at;
    }
}

[[maybe_unused]] static bool j_take(HJson* j, unsigned char c) {
    if (j_peek(j) != c) return false;
    ++j->at;
    j_space(j);
    return true;
}

[[maybe_unused]] static bool j_word(HJson* j, const char* s) {
    size_t len = __builtin_strlen(s);
    if (len > j->input.size - j->at || __builtin_memcmp(j->input.bytes + j->at, s, len)) return false;
    j->at += len;
    return true;
}

[[maybe_unused]] static int j_hex(HJson* j) {
    int code = 0;
    for (int i = 0; i < 4; ++i) {
        int c = j_peek(j);
        if ('0' <= c && c <= '9') code = 16 * code + c - '0';
        else if ('a' <= c && c <= 'f') code = 16 * code + c - 'a' + 10;
        else if ('A' <= c && c <= 'F') code = 16 * code + c - 'A' + 10;
        else { j_expected(j, "a hex digit"); return -1; }
        ++j->at;
    }
    return code;
}

[[maybe_unused]] static bool j_string(HJson* j, Text* text) {
    if (j_peek(j) != '"') return j_expected(j, "a text");
    ++j->at;
    while (j->at < j->input.size) {
        unsigned char c = j_peek(j);
        if (c >= 32 && c != '"' && c != '\\') {
            size_t start = j->at;
            do {
                ++j->at;
                c = j_peek(j);
            } while (c >= 32 && c != '"' && c != '\\');
            h_extend(text, j->input.bytes + start, j->at - start);
            continue;
        }
        if (c < 32) {
            char digits[2] = {(char)('0' + c / 10), (char)('0' + c % 10)};
            return j_error(j, "a text holds a byte below 32 only as an escape, found the byte %t", "", digits + (c < 10), 2 - (c < 10));
        }
        ++j->at;
        if (c == '"') return true;
        if (c == '\\') {
            c = j_peek(j);
            if (!c) return j_expected(j, "an escape");
            ++j->at;
            if (c == 'u') {
                int code = j_hex(j);
                if (code < 0) return false;
                if (code >= 0xd800 && code < 0xdc00) {
                    if (!j_word(j, "\\u")) return j_error(j, "a high half of a pair of escapes has no low half behind it", "", "", 0);
                    int low = j_hex(j);
                    if (low < 0xdc00 || low >= 0xe000) return j_error(j, "a high half of a pair of escapes has no low half behind it", "", "", 0);
                    code = 0x10000 + (code - 0xd800) * 1024 + low - 0xdc00;
                } else if (code >= 0xdc00 && code < 0xe000) {
                    return j_error(j, "a low half of a pair of escapes stands with no high half in front of it", "", "", 0);
                }
                int n = code < 128 ? 1 : code < 2048 ? 2 : code < 65536 ? 3 : 4;
                char bytes[4] = {0};
                for (int k = n - 1; k > 0; --k) { bytes[k] = 128 | (code & 63); code >>= 6; }
                bytes[0] = (n == 1 ? 0 : n == 2 ? 192 : n == 3 ? 224 : 240) | code;
                h_extend(text, bytes, n);
                continue;
            }
            const char* names = "\"\\/bfnrt";
            const char* letter = __builtin_strchr(names, c);
            if (!letter) { --j->at; return j_expected(j, "an escape"); }
            c = "\"\\/\b\f\n\r\t"[letter - names];
        }
        h_extend(text, (const char*)&c, 1);
    }
    return j_expected(j, "a closing quote");
}

static inline bool j_digit(HJson* j) {
    return j_peek(j) >= '0' && j_peek(j) <= '9';
}

[[maybe_unused]] static bool j_number(HJson* j, const char* name, int bits, bool sign, unsigned __int128* whole, double* real) {
    size_t start = j->at;
    bool negative = j_peek(j) == '-';
    if (negative) ++j->at;
    if (!j_digit(j)) return j_expected(j, "a number");
    uint64_t prefix = 0;
    size_t digits = j->at;
    if (j_peek(j) == '0') {
        ++j->at;
    } else if (whole) {
        // Every sequence of up to 19 decimal digits fits in uint64_t.
        do {
            prefix = prefix * 10 + (j->input.bytes[j->at++] - '0');
        } while (j->at - digits < 19 && j_digit(j));
    }
    size_t rest = j->at;
    if (rest == digits || rest - digits == 19) {
        while (j_digit(j)) ++j->at;
    }
    bool fraction = false;
    if (j_peek(j) == '.') {
        fraction = true; ++j->at;
        if (!j_digit(j)) return j_expected(j, "a digit");
        while (j_digit(j)) ++j->at;
    }
    if (j_peek(j) == 'e' || j_peek(j) == 'E') {
        fraction = true; ++j->at;
        if (j_peek(j) == '+' || j_peek(j) == '-') ++j->at;
        if (!j_digit(j)) return j_expected(j, "a digit");
        while (j_digit(j)) ++j->at;
    }
    if (!name) return true;
    const char* first = j->input.bytes + start;
    size_t length = j->at - start;
    unsigned __int128 size = 0;
    if (real || fraction) {
        double number = hl_parse_real(first, length);
        if (real) { *real = number; return true; }
        if (__builtin_floor(number) != number) {
            j->at = start;
            return j_error(j, "expected a whole number, found %t", "", first, length);
        }
        if (__builtin_fabs(number) >= 0x1p127) goto overflow;
        hl_wide_from_real(__builtin_fabs(number), &size);
    } else {
        size = prefix;
        for (size_t i = rest; i < j->at; ++i) {
            unsigned digit = j->input.bytes[i] - '0';
            if (__builtin_mul_overflow(size, 10, &size) ||
                __builtin_add_overflow(size, digit, &size)) goto overflow;
        }
    }
    if (negative && size && !sign) goto overflow;
    if (sign) {
        unsigned __int128 limit = (unsigned __int128)1 << (bits - 1);
        if (size > limit || (!negative && size == limit)) goto overflow;
    } else if (bits < 128 && (size >> bits)) goto overflow;
    *whole = negative ? -size : size;
    return true;
overflow:
    j->at = start;
    return j_error(j, "expected a number that fits in %s, found %t", name, first, length);
}

static inline bool j_named(Text key, const char* name) {
    return key.size == __builtin_strlen(name) && (!key.size || !__builtin_memcmp(key.bytes, name, key.size));
}

[[maybe_unused]] static bool j_skip(HJson* j, unsigned nesting) {
    if (nesting > 512) return j_error(j, "JSON nesting too deep", "", "", 0);
    if (j_word(j, "true") || j_word(j, "false") || j_word(j, "null")) return true;
    unsigned char c = j_peek(j);
    if (c == '"') {
        Text text = {0};
        bool valid = j_string(j, &text);
        h_drop_text(text);
        return valid;
    }
    if (c != '[' && c != '{') return j_number(j, NULL, 0, false, NULL, NULL);
    unsigned char end = c == '[' ? ']' : '}';
    j_take(j, c);
    if (j_take(j, end)) return true;
    for (;;) {
        if (c == '{') {
            Text text = {0};
            bool valid = j_string(j, &text);
            h_drop_text(text);
            if (!valid) return false;
            j_space(j);
            if (!j_take(j, ':')) return j_expected(j, "`:`");
        }
        if (!j_skip(j, nesting + 1)) return false;
        j_space(j);
        if (j_take(j, end)) return true;
        if (!j_take(j, ',')) return j_expected(j, "`,`");
    }
}

typedef struct HNativeLink {
    struct HNativeLink* next;
    HFunction callback;
    void (*release)(void*);
    void* buffer;
} HNativeLink;

typedef struct HNativeOwner {
    _Atomic size_t refs;
    HNativeLink* links;
    _Atomic bool alive;
} HNativeOwner;

typedef struct HNativeListener {
    HNativeOwner* owner;
    HFunction* callbacks[];
} HNativeListener;

typedef struct HNativeSubscription {
    HFunction callback;
    void (*cancel)(struct HNativeSubscription*);
} HNativeSubscription;

[[maybe_unused]] static HNativeOwner* h_native_owner(void) {
    HNativeOwner* owner = hl_alloc_zero(1, sizeof *owner);
    if (!owner) hilen_stop("out of memory");
    owner->refs = 1;
    owner->alive = true;
    hilen_live++;
    return owner;
}

[[maybe_unused]] static HNativeLink* h_native_link(HNativeOwner* owner) {
    HNativeLink* link = hl_alloc_zero(1, sizeof *link);
    if (!link) hilen_stop("out of memory");
    link->next = owner->links;
    owner->links = link;
    return link;
}

[[maybe_unused]] static HFunction* h_native_callback(HNativeOwner* owner, HFunction callback) {
    HNativeLink* link = h_native_link(owner);
    link->callback = callback;
    if (callback.state) callback.state->refs++;
    return &link->callback;
}

[[maybe_unused]] static void* h_native_copy(HNativeOwner* owner, const void* data, size_t size) {
    if (!size) return NULL;
    HNativeLink* link = h_native_link(owner);
    link->buffer = hl_alloc(size);
    if (!link->buffer) hilen_stop("out of memory");
    return __builtin_memcpy(link->buffer, data, size);
}

[[maybe_unused]] static void h_native_free(HNativeOwner* owner) {
    while (owner->links) {
        HNativeLink* link = owner->links;
        owner->links = link->next;
        HClosure* state = link->callback.state;
        if (state && !--state->refs) state->drop(state);
        if (link->release) link->release(link->buffer);
        hl_free(link->buffer);
        hl_free(link);
    }
    hl_free(owner);
    hilen_live--;
}

[[maybe_unused]] static void h_native_destroyed(void* data) {
    HNativeOwner* owner = data;
    owner->alive = false;
    if (!--owner->refs) h_native_free(owner);
}

[[maybe_unused]] static void h_subscription_cancel(HNativeSubscription* ticket) {
    if (!ticket->cancel) return;
    void (*cancel)(HNativeSubscription*) = ticket->cancel;
    ticket->cancel = NULL;
    cancel(ticket);
    HClosure* state = ticket->callback.state;
    if (state && !--state->refs) state->drop(state);
    ticket->callback = (HFunction){0};
}

[[maybe_unused]] static void h_subscription_drop(HNativeSubscription* ticket) {
    h_subscription_cancel(ticket);
    hl_free(ticket);
}

#endif
