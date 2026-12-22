#include <stddef.h>

#include "text.h"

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
static_assert(alignof(Text) == alignof(TextLayout));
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
