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
    void (*drop)(struct HClosure *);
} HClosure;

typedef struct HFunction {
    HClosure *state;
    void (*invoke)(HClosure *, void **, void *);
} HFunction;

typedef struct HHeap {
    void *data;
    size_t strong;
    size_t weak;
    size_t readers;
    bool changing;
} HHeap;

typedef struct HGuard {
    int64_t id;
    _Atomic size_t refs;
} HGuard;

typedef struct HStorage {
    _Atomic size_t refs;
    size_t capacity;
    char bytes[];
} HStorage;

typedef struct HText {
    const char *bytes;
    size_t size;
    HStorage *owner;
} HText;

typedef struct HWriter {
    int32_t stream;
    HText *text;
} HWriter;

#define H_OUT ((HWriter){.stream = HILEN_STREAM_OUTPUT})
#define H_ERR ((HWriter){.stream = HILEN_STREAM_ERRORS})

typedef struct HArray {
    struct HArray *owner;
    void *data;
    int64_t count;
    int64_t capacity;
    _Atomic size_t refs;
} HArray;

[[maybe_unused]] static _Atomic size_t *h_drop_counter(void) {
    _Atomic size_t *count = hl_alloc(sizeof *count);
    if (!count) hilen_stop("out of memory");
    *count = 1;
    hilen_live++;
    return count;
}

[[maybe_unused]] static HHeap *h_heap(const void *item, size_t size) {
    HHeap *heap = hl_alloc(sizeof *heap);
    if (!heap || !(heap->data = hl_alloc(size))) hilen_stop("out of memory");
    __builtin_memcpy(heap->data, item, size);
    heap->strong = 1;
    heap->weak = 1;
    heap->readers = 0;
    heap->changing = false;
    hilen_live++;
    return heap;
}

static inline void *h_heap_place(HHeap *heap, const char *name, bool change, const char *file, int line) {
    if (heap && heap->data && !heap->changing && !(heap->readers && change)) return heap->data;
    h_stop(file, line, !heap ? "this `Weak<%s>` is empty"
        : !heap->data ? "the `%s` of this `Weak` is gone"
        : heap->changing ? "this `%s` is in use by a changing method"
        : "this `%s` is in use by a loop or a call, so it cannot change now", name, 0, 0, 0);
}

#define h_heap_access(heap, name, change) h_heap_place(heap, name, change, __FILE__, __LINE__)

[[maybe_unused]] static void h_extend(HText *dest, const char *bytes, size_t count) {
    if (!count) return;
    size_t limit = SIZE_MAX - sizeof(HStorage) - 1;
    if (count > limit - dest->size) hilen_stop("text too large");
    size_t size = dest->size + count;
    HStorage *old = dest->owner;
    if (!old || old->refs > 1 || dest->bytes != old->bytes || size > old->capacity) {
        size_t capacity = size > limit / 2 ? size : size * 2;
        if (capacity < 32) capacity = 32;
        HStorage *storage = hl_alloc(sizeof *storage + capacity + 1);
        if (!storage) hilen_stop("out of memory");
        storage->capacity = capacity;
        storage->refs = 1;
        hilen_live++;
        if (dest->size) __builtin_memcpy(storage->bytes, dest->bytes, dest->size);
        dest->bytes = storage->bytes;
        dest->owner = storage;
    }
    __builtin_memcpy(dest->owner->bytes + dest->size, bytes, count);
    dest->size = size;
    dest->owner->bytes[size] = 0;
    if (old && old != dest->owner && !--old->refs) {
        hl_free(old);
        hilen_live--;
    }
}

static inline void h_retain_text(HText text) {
    if (text.owner) text.owner->refs++;
}

static inline void h_drop_text(HText text) {
    if (text.owner && !--text.owner->refs) {
        hl_free(text.owner);
        hilen_live--;
    }
}

#define h_text(letters) ((HText){.bytes = letters, .size = sizeof(letters) - 1})

[[maybe_unused]] static HText h_copy_text(HText value) {
    HText copy = {0};
    if (value.bytes) {
        hilen_clones++;
        h_extend(&copy, value.bytes, value.size);
    }
    return copy;
}

static inline void h_add(HText *dest, HText text) {
    h_extend(dest, text.bytes, text.size);
}

[[maybe_unused]] static HText h_join(HText first, HText second) {
    HText joined = {0};
    h_extend(&joined, first.bytes, first.size);
    h_extend(&joined, second.bytes, second.size);
    return joined;
}

[[maybe_unused]] static void h_bytes(const char *bytes, size_t count, HWriter stream) {
    if (!count) return;
    if (stream.stream) hl_write(stream.stream, bytes, count);
    else h_extend(stream.text, bytes, count);
}

[[maybe_unused]] static void h_char(char c, HWriter stream) {
    if (stream.stream) hl_write(stream.stream, &c, 1);
    else h_extend(stream.text, &c, 1);
}

[[maybe_unused]] static void h_string(const char *s, HWriter stream) {
    if (stream.stream) hl_write(stream.stream, s, __builtin_strlen(s));
    else h_extend(stream.text, s, __builtin_strlen(s));
}

[[maybe_unused]] static int h_compare(HText a, HText b) {
    size_t size = a.size < b.size ? a.size : b.size;
    int order = size ? __builtin_memcmp(a.bytes, b.bytes, size) : 0;
    if (order) return order;
    return (a.size > b.size) - (a.size < b.size);
}

[[maybe_unused]] static int64_t h_count(HText text) {
    int64_t count = 0;
    for (size_t i = 0; i < text.size; i++) count += (text.bytes[i] & 192) != 128;
    return count;
}

[[maybe_unused]] static uint8_t h_byte_at(HText text, int64_t i, const char *file, int line) {
    if (i < 0 || (uint64_t)i >= text.size) {
        h_stop(file, line, "the byte %d is out of range of a text of %d bytes", "", i, (int64_t)text.size, 0);
    }
    return (uint8_t)text.bytes[i];
}

[[maybe_unused]] static HText h_Text_part_at(HText text, int64_t start, int64_t end, const char *file, int line) {
    HText out = {0};
    if (end < start) return out;
    if (start < 0 || (uint64_t)end >= text.size) {
        h_stop(file, line, "the part %d to %d is out of range of a text of %d bytes", "", start, end, (int64_t)text.size);
    }
    size_t past = (size_t)end + 1;
    if ((text.bytes[start] & 192) == 128 || (past < text.size && (text.bytes[past] & 192) == 128)) {
        h_stop(file, line, "the part %d to %d of a text cuts a letter", "", start, end, 0);
    }
    if (text.owner) text.owner->refs++;
    return (HText){text.bytes + start, past - start, text.owner};
}

#define h_byte(text, index) h_byte_at(text, index, __FILE__, __LINE__)
#define h_Text_part_view(text, start, end) h_Text_part_at(text, start, end, __FILE__, __LINE__)

[[maybe_unused]] static bool h_starts_with(HText text, HText part) {
    if (!part.size) return true;
    return part.size <= text.size && !__builtin_memcmp(text.bytes, part.bytes, part.size);
}

[[maybe_unused]] static bool h_ends_with(HText text, HText part) {
    if (!part.size) return true;
    return part.size <= text.size && !__builtin_memcmp(text.bytes + (text.size - part.size), part.bytes, part.size);
}

[[maybe_unused]] static bool h_contains(HText text, HText part) {
    if (!part.size) return true;
    for (size_t i = 0; i + part.size <= text.size; i++)
        if (!__builtin_memcmp(text.bytes + i, part.bytes, part.size)) return true;
    return false;
}

[[maybe_unused]] static void h_quote(HWriter stream, HText text) {
    h_char('"', stream);
    for (size_t i = 0; i < text.size; i++) {
        unsigned char c = text.bytes[i];
        if (c == '\n') h_string("\\n", stream);
        else if (c == '\t') h_string("\\t", stream);
        else {
            if (c == '"' || c == '\\' || c == '{') h_char('\\', stream);
            h_char(c, stream);
        }
    }
    h_char('"', stream);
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

static inline void h_retain_list(HArray *list) {
    if (list) list->refs++;
}

/* A slice holds the list it is a part of, and a dictionary its index. */
[[maybe_unused]] static void h_drop_list(HArray *list) {
    while (list && !--list->refs) {
        HArray *owner = list->owner;
        hilen_live--;
        if (!owner || list->capacity) {
            hl_free(owner);
            hl_free(list->data);
            owner = NULL;
        }
        hl_free(list);
        list = owner;
    }
}

[[maybe_unused]] static void h_drop_texts(HArray *list) {
    while (list && !--list->refs) {
        HArray *owner = list->owner;
        hilen_live--;
        if (!owner) {
            for (int64_t i = 0; i < list->count; i++) h_drop_text(((HText *)list->data)[i]);
            hl_free(list->data);
        }
        hl_free(list);
        list = owner;
    }
}

static inline void h_retain_heap(HHeap *heap) {
    if (heap) heap->strong++;
}

static inline void h_retain_weak(HHeap *heap) {
    if (heap) heap->weak++;
}

static inline void h_drop_weak(HHeap *heap) {
    if (heap && !--heap->weak) {
        hl_free(heap);
        hilen_live--;
    }
}

static inline void h_retain_function(HFunction function) {
    if (function.state) function.state->refs++;
}

static inline void h_drop_function(HFunction function) {
    if (function.state && !--function.state->refs) function.state->drop(function.state);
}

/* Writes parts into a text by the codes that hilen_print_parts takes. */
[[maybe_unused]] static HText h_format(const char *format, const HilenPart *parts) {
    HText out = {0};
    HWriter to = {.text = &out};
    for (const char *at; (at = __builtin_strchr(format, '%')); format = at + 2) {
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
static inline void *h_pair_at(void *pair, const char *file, int line) {
    if (!pair) h_stop(file, line, "the dictionary has no such key", "", 0, 0, 0);
    return pair;
}

#define h_found(pair) ((typeof(pair))h_pair_at(pair, __FILE__, __LINE__))
#define h_inside(type, heap, name, change) ((type *)h_heap_place(heap, name, change, __FILE__, __LINE__))

[[maybe_unused]] static HArray *h_array(void) {
    HArray *a = hl_alloc_zero(1, sizeof *a);
    if (!a) hilen_stop("out of memory");
    a->refs = 1;
    hilen_live++;
    return a;
}

static inline int64_t h_index(int64_t index, int64_t count, const char *file, int line) {
    if ((uint64_t)index >= (uint64_t)count) {
        h_stop(file, line, "the index %d is out of range of an array of %d elements", "", index, count, 0);
    }
    return index;
}

#define h_check_index(index, count) h_index(index, count, __FILE__, __LINE__)
#define h_item(type, array, index) (*(type *)h_slot(array, index, sizeof(type), __FILE__, __LINE__))

static inline void *h_slot(HArray *array, int64_t index, size_t width, const char *file, int line) {
    return (char *)array->data + h_index(index, array->count, file, line) * width;
}

[[maybe_unused]] static void h_reserve_at(HArray *array, int64_t count, size_t width, const char *file, int line) {
    if (count < 0) {
        h_stop(file, line, "`reserve` takes a count from 0 on, not %d", "", count, 0, 0);
    }
    if (count <= array->capacity) return;
    if ((uint64_t)count > SIZE_MAX / width) hilen_stop("array too large");
    void *data = hl_resize(array->data, count * width);
    if (!data) hilen_stop("out of memory");
    array->data = data;
    array->capacity = count;
}

[[maybe_unused]] static HArray *h_Array_slice_at(HArray *base, int64_t first, int64_t last, size_t width, const char *file, int line) {
    if (first > last) return h_array();
    if (first < 0 || last >= base->count) {
        h_stop(file, line, "the slice %d to %d is out of range of an array of %d elements", "", first, last, base->count);
    }
    HArray *view = h_array();
    view->owner = base->owner ? base->owner : base;
    view->owner->refs++;
    view->data = (char *)base->data + first * width;
    view->count = last - first + 1;
    return view;
}

#define h_reserve(array, count, width) h_reserve_at(array, count, width, __FILE__, __LINE__)
#define h_Array_slice_view(array, first, last, width) h_Array_slice_at(array, first, last, width, __FILE__, __LINE__)

#define h_list(type, ...) h_list_of((type[]){__VA_ARGS__}, sizeof((type[]){__VA_ARGS__}) / sizeof(type), sizeof(type))
#define h_push(type, array, ...) h_append(array, (type[]){__VA_ARGS__}, sizeof(type))

[[maybe_unused]] static void h_append(HArray *a, const void *value, size_t width) {
    if (a->count == a->capacity) {
        if (a->capacity > INT64_MAX / 2) hilen_stop("array too large");
        int64_t capacity = a->capacity ? a->capacity * 2 : 4;
        if ((uint64_t)capacity > SIZE_MAX / width) hilen_stop("array too large");
        void *data = hl_resize(a->data, capacity * width);
        if (!data) hilen_stop("out of memory");
        a->data = data;
        a->capacity = capacity;
    }
    __builtin_memcpy((char *)a->data + a->count * width, value, width);
    a->count++;
}

[[maybe_unused]] static void h_release_failure(void *context) {
    HFunction *fn = context;
    if (fn->state && !--fn->state->refs) fn->state->drop(fn->state);
    hl_free(fn);
}

[[maybe_unused]] static void h_invoke_failure(void *context, const char *message, size_t size) {
    HFunction *fn = context;
    HText text = {message, size, NULL};
    fn->invoke(fn->state, (void *[]){&text}, NULL);
}

[[maybe_unused]] static void h_register_failure(HFunction fn) {
    HFunction *saved = hl_alloc(sizeof *saved);
    if (!saved) hilen_stop("out of memory");
    if (fn.state) fn.state->refs++;
    *saved = fn;
    hilen_set_failure_handler((HilenFailureHandler){saved, h_invoke_failure, h_release_failure});
}

static inline TextView h_view(HText text) {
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

[[maybe_unused]] static int64_t *h_text_order(HArray *map, size_t width) {
    if (!map->count) return NULL;
    int64_t *order = hl_alloc(map->count * sizeof *order);
    if (!order) hilen_stop("out of memory");
    Dictionary positions = Dictionary_new(map->count, &h_position_type);
    for (int64_t i = 0; i < map->count; i++) {
        const HText *name = (const HText *)((const char *)map->data + i * width);
        Text key = {.view = h_view(*name)};
        Dictionary_put(&positions, &key, &i, &h_position_type);
    }
    Array keys = Dictionary_keys(&positions, &h_position_type);
    for (int64_t i = 0; i < keys.count; i++) {
        Text *key = &((Text *)keys.data)[i];
        order[i] = *(int64_t *)Dictionary_index(&positions, key, &h_position_type);
    }
    Array_drop(keys, &(hilen_type){.size = sizeof(Text)});
    Dictionary_drop(positions, &h_position_type);
    return order;
}

[[maybe_unused]] static HText h_import_text(Text text) {
    HText imported = {0};
    h_extend(&imported, text.view.bytes, text.view.length);
    Text_drop(text);
    return imported;
}

[[maybe_unused]] static HArray *h_import_texts(Array list) {
    HArray *values = h_array();
    for (int64_t i = 0; i < list.count; i++) {
        HText text = h_import_text(((Text *)list.data)[i]);
        h_append(values, &text, sizeof text);
    }
    Array_drop(list, &(hilen_type){.size = sizeof(Text)});
    return values;
}

[[maybe_unused]] static HArray *h_import_bytes(Array list) {
    HArray *values = h_array();
    if (list.count) {
        values->data = hl_alloc(list.count);
        if (!values->data) hilen_stop("out of memory");
        values->count = values->capacity = list.count;
        __builtin_memcpy(values->data, list.data, list.count);
    }
    Array_drop(list, &(hilen_type){.size = 1});
    return values;
}

/* A part of a text shares its storage. */
static inline HText h_share(HText text, TextView part) {
    if (text.owner) text.owner->refs++;
    return (HText){part.bytes, (size_t)part.length, text.owner};
}

static inline HText h_trim(HText text) {
    return h_share(text, Text_trim_view(h_view(text)));
}

[[maybe_unused]] static HArray *h_share_texts(Array views, HText text) {
    HArray *parts = h_array();
    h_reserve(parts, views.count, sizeof(HText));
    for (int64_t i = 0; i < views.count; i++) {
        ((HText *)parts->data)[i] = h_share(text, ((Text *)views.data)[i].view);
    }
    parts->count = views.count;
    Array_drop(views, &(hilen_type){.size = sizeof(Text)});
    return parts;
}

[[maybe_unused]] static HText h_join_path(HText folder, HText name) {
    HText result = {0};
    if (folder.size && (!name.size || name.bytes[0] != '/')) {
        h_extend(&result, folder.bytes, folder.size);
        if (name.size && folder.bytes[folder.size - 1] != '/') h_extend(&result, "/", 1);
    }
    h_extend(&result, name.bytes, name.size);
    return result;
}

[[maybe_unused]] static Result_Captured h_run(HText program, HArray *args, HText folder, Array variables, Text invalid, bool collect) {
    Array arguments = Array_new(args->count, &(hilen_type){.size = sizeof(Text)});
    for (int64_t i = 0; i < args->count; i++)
        ((Text *)arguments.data)[i] = (Text){.view = h_view(((HText *)args->data)[i])};
    Result_Captured result = invalid.view.bytes
        ? (Result_Captured){.tag = RESULT_ERR, .as.Err = {invalid}}
        : Captured_execute(h_view(program), &arguments, h_view(folder), &variables, collect);
    Array_drop(arguments, &(hilen_type){.size = sizeof(Text)});
    for (int64_t i = 0; i < variables.count; i++) Text_drop(((Text *)variables.data)[i]);
    Array_drop(variables, &(hilen_type){.size = sizeof(Text)});
    return result;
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

[[maybe_unused]] static HGuard *h_guard(int64_t owner, bool wait) {
    int64_t id = hilen_guard(owner, wait, true);
    if (!id) return NULL;
    HGuard *guard = hl_alloc(sizeof *guard);
    if (!guard) hilen_stop("out of memory");
    guard->id = id;
    guard->refs = 1;
    return guard;
}

[[maybe_unused]] static HArray *h_list_of(const void *items, size_t count, size_t width) {
    HArray *list = h_array();
    h_reserve(list, (int64_t)count, width);
    __builtin_memcpy(list->data, items, count * width);
    list->count = (int64_t)count;
    return list;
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

typedef uint64_t (*HHash)(const void *key);
typedef bool (*HSame)(const void *key, const void *other);

static inline bool h_index_knows(const HIndex *index, const HArray *map, size_t width, size_t key_size) {
    if (!index || index->count > map->count) return false;
    if (!index->count) return true;
    size_t size = key_size < sizeof index->last ? key_size : sizeof index->last;
    return !__builtin_memcmp(index->last, (const char *)map->data + (index->count - 1) * width, size);
}

[[maybe_unused]] static HIndex *h_index_pairs(HArray *map, size_t width, size_t key_size, HHash hash) {
    HIndex *index = (HIndex *)map->owner;
    if (!h_index_knows(index, map, width, key_size) || (size_t)map->count * 4 > (index->mask + 1) * 3) {
        size_t slots = 32;
        while (slots < (size_t)map->count * 2) slots *= 2;
        hl_free(index);
        index = hl_alloc_zero(1, sizeof *index + slots * sizeof index->slots[0]);
        if (!index) hilen_stop("out of memory");
        index->mask = slots - 1;
        map->owner = (HArray *)index;
    }
    if (index->count == map->count) return index;
    for (; index->count < map->count; index->count++) {
        size_t at = hash((const char *)map->data + index->count * width) & index->mask;
        while (index->slots[at]) at = (at + 1) & index->mask;
        index->slots[at] = (uint32_t)index->count + 1;
    }
    size_t size = key_size < sizeof index->last ? key_size : sizeof index->last;
    __builtin_memcpy(index->last, (const char *)map->data + (index->count - 1) * width, size);
    return index;
}

static inline void *h_find_pair(HArray *map, const void *key, size_t width, size_t key_size, HHash hash, HSame same) {
    if (map->count <= 8 || map->count >= INT32_MAX) {
        for (int64_t i = 0; i < map->count; i++) {
            void *pair = (char *)map->data + i * width;
            if (same(pair, key)) return pair;
        }
        return NULL;
    }
    const HIndex *index = h_index_pairs(map, width, key_size, hash);
    for (size_t at = hash(key) & index->mask; index->slots[at]; at = (at + 1) & index->mask) {
        void *pair = (char *)map->data + (index->slots[at] - 1) * width;
        if (same(pair, key)) return pair;
    }
    return NULL;
}

[[maybe_unused]] static uint64_t h_hash_text(const void *key) {
    const HText *text = key;
    uint64_t hash = 0x9e3779b97f4a7c15u ^ text->size;
    size_t i = 0;
    for (; i + 8 <= text->size; i += 8) {
        uint64_t part = 0;
        __builtin_memcpy(&part, text->bytes + i, 8);
        hash = (hash ^ part) * 0xbf58476d1ce4e5b9u;
        hash ^= hash >> 29;
    }
    for (; i < text->size; i++) hash = (hash ^ (unsigned char)text->bytes[i]) * 0x100000001b3u;
    hash ^= hash >> 32;
    return hash;
}

[[maybe_unused]] static bool h_same_text(const void *key, const void *other) {
    const HText *one = key;
    const HText *two = other;
    return one->size == two->size && (!one->size || !__builtin_memcmp(one->bytes, two->bytes, one->size));
}

static inline uint64_t h_hash_bits(uint64_t bits) {
    bits = (bits ^ bits >> 30) * 0xbf58476d1ce4e5b9u;
    bits = (bits ^ bits >> 27) * 0x94d049bb133111ebu;
    return bits ^ bits >> 31;
}

[[maybe_unused]] static HText h_letter_at(int64_t code, const char *file, int line) {
    if (code < 0 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
        h_stop(file, line, "%d is the number of no letter", "", code, 0, 0);
    }
    return h_import_text(hilen_letter(code));
}

[[maybe_unused]] static Time h_time_at(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute, int64_t second, const char *file, int line) {
    int64_t parts[6] = {year, month, day, hour, minute, second};
    for (size_t i = 0; i < 6; i++) {
        if (parts[i] < INT32_MIN + INT64_C(1900) || parts[i] > INT32_MAX) {
            h_stop(file, line, "the part %d of a time is too big", "", parts[i], 0, 0);
        }
    }
    return hilen_time(year, month, day, hour, minute, second);
}

static inline void h_task_wait_at(int64_t task, void *output, int32_t interruptible, const char *file, int line) {
    if (!hilen_task_finish(task, output, interruptible)) h_stop(file, line, "cancelled task has no result", "", 0, 0, 0);
}

static inline void h_refuse_null_at(const void *address, const char *function, const char *file, int line) {
    if (!address) h_stop(file, line, "the C function `%s` gave NULL, and its head has no `?` for it", function, 0, 0, 0);
}

#define h_letter(code) h_letter_at(code, __FILE__, __LINE__)
#define h_time(...) h_time_at(__VA_ARGS__, __FILE__, __LINE__)
#define h_task_wait(task, output, interruptible) h_task_wait_at(task, output, interruptible, __FILE__, __LINE__)
#define h_refuse_null(address, function) h_refuse_null_at(address, function, __FILE__, __LINE__)

typedef struct HJson {
    HText input;
    HText error;
    HText path;
    HText out;
    size_t at;
    unsigned depth;
    bool pretty;
    const char *file;
    int line;
} HJson;

static inline void j_put(HJson *j, const char *s) {
    h_extend(&j->out, s, __builtin_strlen(s));
}

[[maybe_unused]] static void j_line(HJson *j) {
    if (!j->pretty) return;
    j_put(j, "\n");
    for (unsigned i = 0; i < j->depth; ++i) j_put(j, "  ");
}

[[maybe_unused]] static void j_item(HJson *j, bool *first) {
    if (!*first) j_put(j, ",");
    j_line(j);
    *first = false;
}

[[maybe_unused]] static void j_open(HJson *j, const char *op) {
    if (++j->depth > 512) h_stop(j->file, j->line, "JSON nesting too deep", "", 0, 0, 0);
    j_put(j, op);
}

[[maybe_unused]] static void j_close(HJson *j, const char *op, bool first) {
    --j->depth;
    if (!first) j_line(j);
    j_put(j, op);
}

[[maybe_unused]] static void j_key(HJson *j, const char *key) {
    j_put(j, "\"");
    j_put(j, key);
    j_put(j, j->pretty ? "\": " : "\":");
}

[[maybe_unused]] static void j_quoted(HJson *j, HText text) {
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

[[maybe_unused]] static void j_field(HJson *j, const char *name) {
    if (j->path.size) h_extend(&j->path, ".", 1);
    h_extend(&j->path, name, __builtin_strlen(name));
}

[[maybe_unused]] static void j_index(HJson *j, int64_t i) {
    HWriter path = {.text = &j->path};
    h_char('[', path);
    h_whole(path, (unsigned __int128)(__int128)i, i < 0);
    h_char(']', path);
}

[[maybe_unused]] static void j_real_error(HJson *j, double number) {
    HText why = {0};
    HWriter out = {.text = &why};
    h_string("json cannot write ", out);
    h_string(number != number ? "nan" : number > 0 ? "inf" : "-inf", out);
    if (j->path.size) {
        h_string(", at ", out);
        h_bytes(j->path.bytes, j->path.size, out);
    }
    h_stop(j->file, j->line, "%s", why.bytes, 0, 0, 0);
}

/* Each %s of message writes name and each %t writes the found text. */
[[maybe_unused]] static bool j_error(HJson *j, const char *message, const char *name, const char *found, size_t size) {
    if (j->error.size) return false;
    size_t line = 1, col = 1;
    for (size_t i = 0; i < j->at; ++i) {
        unsigned char c = j->input.bytes[i];
        if (c == '\n') { ++line; col = 1; }
        else if ((c & 192) != 128) ++col;
    }
    HWriter error = {.text = &j->error};
    if (j->path.size) {
        h_bytes(j->path.bytes, j->path.size, error);
        h_string(" at ", error);
    }
    h_whole(error, line, false);
    h_char(':', error);
    h_whole(error, col, false);
    h_string(": ", error);
    for (const char *mark; (mark = __builtin_strchr(message, '%')); message = mark + 2) {
        h_bytes(message, (size_t)(mark - message), error);
        if (mark[1] == 's') h_string(name, error);
        else h_bytes(found, size, error);
    }
    h_string(message, error);
    return false;
}

[[maybe_unused]] static bool j_expected(HJson *j, const char *what) {
    if (j->at == j->input.size) return j_error(j, "expected %s, found the end of the text", what, "", 0);
    size_t end = j->at + 1;
    while (end < j->input.size && (j->input.bytes[end] & 192) == 128) ++end;
    return j_error(j, "expected %s, found \"%t\"", what, j->input.bytes + j->at, end - j->at);
}

static inline unsigned char j_peek(HJson *j) {
    return j->at < j->input.size ? j->input.bytes[j->at] : 0;
}

static inline void j_space(HJson *j) {
    while (j_peek(j) && __builtin_strchr(" \t\r\n", j_peek(j))) ++j->at;
}

[[maybe_unused]] static bool j_take(HJson *j, unsigned char c) {
    if (j_peek(j) != c) return false;
    ++j->at;
    j_space(j);
    return true;
}

[[maybe_unused]] static bool j_word(HJson *j, const char *s) {
    size_t len = __builtin_strlen(s);
    if (len > j->input.size - j->at || __builtin_memcmp(j->input.bytes + j->at, s, len)) return false;
    j->at += len;
    return true;
}

[[maybe_unused]] static int j_hex(HJson *j) {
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

[[maybe_unused]] static bool j_string(HJson *j, HText *text) {
    if (j_peek(j) != '"') return j_expected(j, "a text");
    ++j->at;
    while (j->at < j->input.size) {
        unsigned char c = j_peek(j);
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
            const char *names = "\"\\/bfnrt";
            const char *letter = __builtin_strchr(names, c);
            if (!letter) { --j->at; return j_expected(j, "an escape"); }
            c = "\"\\/\b\f\n\r\t"[letter - names];
        }
        h_extend(text, (const char *)&c, 1);
    }
    return j_expected(j, "a closing quote");
}

static inline bool j_digit(HJson *j) {
    return j_peek(j) >= '0' && j_peek(j) <= '9';
}

[[maybe_unused]] static bool j_number(HJson *j, const char *name, int bits, bool sign, unsigned __int128 *whole, double *real) {
    size_t start = j->at;
    bool negative = j_peek(j) == '-';
    if (negative) ++j->at;
    if (!j_digit(j)) return j_expected(j, "a number");
    size_t digits = j->at;
    if (j_peek(j) == '0') ++j->at;
    else while (j_digit(j)) ++j->at;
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
    const char *first = j->input.bytes + start;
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
        for (size_t i = digits; i < j->at; ++i) {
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

static inline bool j_named(HText key, const char *name) {
    return key.size == __builtin_strlen(name) && (!key.size || !__builtin_memcmp(key.bytes, name, key.size));
}

[[maybe_unused]] static bool j_skip(HJson *j, unsigned nesting) {
    if (nesting > 512) return j_error(j, "JSON nesting too deep", "", "", 0);
    if (j_word(j, "true") || j_word(j, "false") || j_word(j, "null")) return true;
    unsigned char c = j_peek(j);
    if (c == '"') {
        HText text = {0};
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
            HText text = {0};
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
    struct HNativeLink *next;
    HFunction callback;
    void (*release)(void *);
    void *buffer;
} HNativeLink;

typedef struct HNativeOwner {
    _Atomic size_t refs;
    HNativeLink *links;
    _Atomic bool alive;
} HNativeOwner;

typedef struct HNativeListener {
    HNativeOwner *owner;
    HFunction *callbacks[];
} HNativeListener;

typedef struct HNativeSubscription {
    HFunction callback;
    void (*cancel)(struct HNativeSubscription *);
} HNativeSubscription;

[[maybe_unused]] static HNativeOwner *h_native_owner(void) {
    HNativeOwner *owner = hl_alloc_zero(1, sizeof *owner);
    if (!owner) hilen_stop("out of memory");
    owner->refs = 1;
    owner->alive = true;
    hilen_live++;
    return owner;
}

[[maybe_unused]] static HNativeLink *h_native_link(HNativeOwner *owner) {
    HNativeLink *link = hl_alloc_zero(1, sizeof *link);
    if (!link) hilen_stop("out of memory");
    link->next = owner->links;
    owner->links = link;
    return link;
}

[[maybe_unused]] static HFunction *h_native_callback(HNativeOwner *owner, HFunction callback) {
    HNativeLink *link = h_native_link(owner);
    link->callback = callback;
    if (callback.state) callback.state->refs++;
    return &link->callback;
}

[[maybe_unused]] static void *h_native_copy(HNativeOwner *owner, const void *data, size_t size) {
    if (!size) return NULL;
    HNativeLink *link = h_native_link(owner);
    link->buffer = hl_alloc(size);
    if (!link->buffer) hilen_stop("out of memory");
    return __builtin_memcpy(link->buffer, data, size);
}

[[maybe_unused]] static void h_native_free(HNativeOwner *owner) {
    while (owner->links) {
        HNativeLink *link = owner->links;
        owner->links = link->next;
        HClosure *state = link->callback.state;
        if (state && !--state->refs) state->drop(state);
        if (link->release) link->release(link->buffer);
        hl_free(link->buffer);
        hl_free(link);
    }
    hl_free(owner);
    hilen_live--;
}

[[maybe_unused]] static void h_native_destroyed(void *data) {
    HNativeOwner *owner = data;
    owner->alive = false;
    if (!--owner->refs) h_native_free(owner);
}

[[maybe_unused]] static void h_subscription_cancel(HNativeSubscription *ticket) {
    if (!ticket->cancel) return;
    void (*cancel)(HNativeSubscription *) = ticket->cancel;
    ticket->cancel = NULL;
    cancel(ticket);
    HClosure *state = ticket->callback.state;
    if (state && !--state->refs) state->drop(state);
    ticket->callback = (HFunction){0};
}

[[maybe_unused]] static void h_subscription_drop(HNativeSubscription *ticket) {
    h_subscription_cancel(ticket);
    hl_free(ticket);
}

#endif
