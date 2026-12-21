#include "../std/core.h"
#include "../std/hilen_sync.h"
#include "../std/storage.h"
#include <limits.h>
#include <stdarg.h>

#define SQLITE_OS_OTHER 1
#define SQLITE_THREADSAFE 1
#define SQLITE_OMIT_AUTOINIT 1
#define SQLITE_OMIT_LOAD_EXTENSION 1
#define SQLITE_OMIT_WAL 1
#define SQLITE_OMIT_LOCALTIME 1
#define SQLITE_OMIT_SHARED_CACHE 1
#define SQLITE_WITHOUT_ZONEMALLOC 1
#define SQLITE_MAX_MMAP_SIZE 0
#define SQLITE_MAX_WORKER_THREADS 0
#define SQLITE_API static
#define HAVE_STDINT_H 1
#define NDEBUG 1
#undef assert
#define assert(x) ((void)0)
#define malloc hl_alloc
#define realloc hl_resize
#define free hl_free
#define memcpy __builtin_memcpy
#define memmove __builtin_memmove
#define memset __builtin_memset
#define memcmp __builtin_memcmp
#define memchr __builtin_memchr
#define strlen __builtin_strlen
#define strcmp __builtin_strcmp
#define strncmp __builtin_strncmp
#define strchr __builtin_strchr
#define strrchr __builtin_strrchr
#define strspn __builtin_strspn
#define strcspn __builtin_strcspn
#define strnlen hl_bounded_length
#define fabs __builtin_fabs
#define isnan __builtin_isnan
#define isinf __builtin_isinf

static size_t hl_bounded_length(const char *text, size_t max) {
    size_t n = 0;
    while (n < max && text[n]) n++;
    return n;
}
