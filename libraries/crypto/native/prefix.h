#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wparentheses-equality"
#include "../std/core.h"
#include "../std/storage.h"
#include <limits.h>
#include <stdarg.h>

#define memcpy __builtin_memcpy
#define memmove __builtin_memmove
#define memset __builtin_memset
#define memcmp __builtin_memcmp
#define memchr __builtin_memchr
#define strlen __builtin_strlen
#define strcmp __builtin_strcmp
#define strncmp __builtin_strncmp
#define strstr __builtin_strstr
