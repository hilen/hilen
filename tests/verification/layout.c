#include <stddef.h>

#include "text.h"

#ifdef PROOF_POINTER
static_assert(sizeof(int) == 4);
static_assert(sizeof(void *) == PROOF_POINTER);
static_assert(sizeof(size_t) == PROOF_POINTER);
static_assert(sizeof(long) == PROOF_LONG);
#endif

typedef struct ArrayLayout {
    Array *owner;
    void *data;
    int64_t count;
    int64_t capacity;
    size_t refs;
} ArrayLayout;

static_assert(sizeof(Array) == sizeof(ArrayLayout));
static_assert(alignof(Array) == alignof(ArrayLayout));
static_assert(offsetof(Array, owner) == offsetof(ArrayLayout, owner));
static_assert(offsetof(Array, data) == offsetof(ArrayLayout, data));
static_assert(offsetof(Array, count) == offsetof(ArrayLayout, count));
static_assert(offsetof(Array, capacity) == offsetof(ArrayLayout, capacity));
static_assert(offsetof(Array, refs) == offsetof(ArrayLayout, refs));
static_assert(sizeof(_Atomic size_t) == sizeof(size_t));
static_assert(alignof(_Atomic size_t) == alignof(size_t));

typedef struct TextLayout {
    TextView view;
    HStorage *owner;
} TextLayout;

typedef struct StorageLayout {
    size_t refs;
    size_t capacity;
} StorageLayout;

static_assert(offsetof(Text, bytes) == offsetof(TextView, bytes));
static_assert(offsetof(Text, size) == offsetof(TextView, length));
static_assert(offsetof(Text, owner) == offsetof(TextLayout, owner));
static_assert(sizeof(Text) == sizeof(TextLayout));
static_assert(sizeof(Text) >= 2);
static_assert(alignof(Text) == alignof(TextLayout));
static_assert(alignof(max_align_t) % alignof(Text) == 0);
static_assert(sizeof(Text) % alignof(Text) == 0);
static_assert(sizeof(int64_t) == 8);
static_assert(sizeof(const char *) == sizeof(void *));
static_assert(sizeof(HStorage *) == sizeof(void *));
static_assert(alignof(const char *) == alignof(HStorage *));
static_assert(alignof(max_align_t) % alignof(HStorage *) == 0);
static_assert(alignof(max_align_t) % alignof(int64_t) == 0);
static_assert(sizeof(Text) % alignof(HStorage *) == 0);
static_assert(sizeof(Text) % alignof(int64_t) == 0);
static_assert(offsetof(Text, bytes) == 0);
static_assert(offsetof(Text, size) >= sizeof(void *));
static_assert(offsetof(Text, owner) >= offsetof(Text, size) + sizeof(int64_t));
static_assert(offsetof(Text, owner) + sizeof(void *) <= sizeof(Text));
static_assert(offsetof(Text, bytes) % alignof(const char *) == 0);
static_assert(offsetof(Text, size) % alignof(int64_t) == 0);
static_assert(offsetof(Text, owner) % alignof(HStorage *) == 0);
static_assert(offsetof(HStorage, capacity) == offsetof(StorageLayout, capacity));
static_assert(offsetof(HStorage, bytes) == sizeof(StorageLayout));
static_assert(sizeof(HStorage) == sizeof(StorageLayout));
static_assert(alignof(HStorage) == alignof(StorageLayout));

typedef struct IndexLayout {
    Option_Case tag;
    int64_t index;
} IndexLayout;

static_assert(_Generic((uint8_t)0, unsigned char: 1, default: 0));
static_assert(offsetof(Option_I64, as.Some.value_0) == offsetof(IndexLayout, index));
static_assert(sizeof(Option_I64) == sizeof(IndexLayout));
static_assert(alignof(Option_I64) == alignof(IndexLayout));
