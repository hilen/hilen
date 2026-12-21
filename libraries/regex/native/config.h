#define hidden static
#define RE_DUP_MAX 255
#define MB_LEN_MAX 4
#define regoff_t int64_t
#define wint_t uint32_t
#define wchar_t int32_t
#define wctype_t int32_t
#define isblank(c) ((c) == ' ' || (c) == '\t')
#define isdigit(c) ((unsigned)(c) - '0' < 10)
#define malloc hl_alloc
#define realloc hl_resize
#define free hl_free
#define calloc hl_alloc_zero
#define strcmp __builtin_strcmp
#define strncmp __builtin_strncmp
#define strlen __builtin_strlen
#define memcmp __builtin_memcmp
#define memcpy __builtin_memcpy
#define memmove __builtin_memmove
#define memset __builtin_memset
#define strchr __builtin_strchr
#define regcomp hl_tre_compile
#define regexec hl_tre_exec
#define regfree hl_tre_free

static bool wcschr(const int32_t *letters, uint32_t value) {
    for (; *letters; letters++) if ((uint32_t)*letters == value) return true;
    return false;
}

static int mbtowc(int32_t *out, const char *input, size_t count) {
    const uint8_t *s = (const uint8_t *)input;
    if (!count) return -1;
    if (*s < 128) {
        *out = *s;
        return *s != 0;
    }
    if (*s < 194 || *s > 244) return -1;
    int n = *s < 224 ? 2 : *s < 240 ? 3 : 4;
    if ((size_t)n > count) return -1;
    int32_t c = *s & (127 >> n);
    for (int i = 1; i < n; i++) {
        if ((s[i] & 192) != 128) return -1;
        c = (c << 6) | (s[i] & 63);
    }
    if ((n == 3 && c < 2048) || (n == 4 && c < 65536) || (c >= 0xd800 && c <= 0xdfff) || c > 0x10ffff) return -1;
    *out = c;
    return n;
}

#define CHARCLASS_NAME_MAX 14
static void tre_sort(void *data, size_t count, size_t width, int (*less)(const void *, const void *)) {
    uint8_t *base = data;
    for (size_t gap = count / 2; gap; gap /= 2) {
        for (size_t i = gap; i < count; i++) {
            for (size_t j = i; j >= gap; j -= gap) {
                uint8_t *a = base + (j - gap) * width, *b = base + j * width;
                if (less(a, b) <= 0) break;
                for (size_t k = 0; k < width; k++) {
                    uint8_t byte = a[k];
                    a[k] = b[k];
                    b[k] = byte;
                }
            }
        }
    }
}
#define qsort tre_sort

#define towlower hl_tre_lower
#define towupper hl_tre_upper
