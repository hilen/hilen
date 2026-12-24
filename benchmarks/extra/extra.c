#include <ctype.h>
#include <stdio.h>
#include "patterns.h"

static long fib(long n) {
    return n < 2 ? n : fib(n - 1) + fib(n - 2);
}

static void mandelbrot(long n) {
    printf("P4\n%ld %ld\n", n, n);
    for (long y = 0; y < n; y++) {
        unsigned char bits = 0;
        for (long x = 0; x < n; x++) {
            double cr = 2.0*x/n - 1.5, ci = 2.0*y/n - 1, r = 0, t = 0;
            for (int j = 0; j < 50 && r*r + t*t <= 4; j++) {
                double next = r*r - t*t + cr;
                t = 2*r*t + ci;
                r = next;
            }
            bits = bits * 2 + (r*r + t*t <= 4);
            if (x % 8 == 7) putchar(bits);
        }
    }
}

static void pidigits(long n) {
    long len = (n + 10) * 10 / 3 + 1;
    long *cells = malloc(len * sizeof(long)), *digits = malloc((n + 10) * sizeof(long));
    for (long i = 0; i < len; i++) cells[i] = 2;
    for (long j = 0; j < n + 10; j++) {
        long carry = 0;
        for (long i = len; i > 0; i--) {
            long v = 10 * cells[i-1] + carry * i;
            cells[i-1] = v % (2*i - 1);
            carry = v / (2*i - 1);
        }
        cells[0] = carry % 10;
        digits[j] = carry / 10;
        if (digits[j] == 10) {
            long at = j - 1;
            while (digits[at] == 9) digits[at--] = 0;
            digits[at]++;
            digits[j] = 0;
        }
    }
    for (long j = 0; j < n; j++) {
        putchar('0' + digits[j]);
        if (j % 10 == 9) printf("\t:%ld\n", j + 1);
    }
    free(cells);
    free(digits);
}

static const char *patterns[] = {"agggtaaa|tttaccct", "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t", "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct", "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct"};
static const char *rules[] = {"tHa[Nt]", "aND|caN|Ha[DS]|WaS", "a[NSt]|BY", "<[^>]*>", "\\|[^|][^|]*\\|"};
static const char *replacements[] = {"<4>", "<3>", "<2>", "|", "-"};
static const char *queries[] = {"GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"};
static const char *letters = "ACGTUMRWSYKVHDBN";
static const char *pairs = "TGCAAKYWSRMBDHVN";

static char *read_input(const char *kind, long n) {
    char path[80];
    snprintf(path, sizeof path, "target/%s-%ld", kind, n);
    FILE *file = fopen(path, "rb");
    if (!file) abort();
    fseek(file, 0, SEEK_END);
    long len = ftell(file);
    rewind(file);
    char *text = malloc(len + 1);
    if (fread(text, 1, len, file) != (size_t)len) abort();
    text[len] = 0;
    fclose(file);
    return text;
}

static void regexredux(char *input) {
    char *text = substitute_all(">[^\n]*\n|\n", "", input);
    size_t size = strlen(text);
    for (int i = 0; i < 9; i++)
        printf("%s %d\n", patterns[i], count_matches(patterns[i], text));
    for (int i = 0; i < 5; i++) {
        char *next = substitute_all(rules[i], replacements[i], text);
        free(text);
        text = next;
    }
    printf("\n%zu\n%zu\n%zu\n", strlen(input), size, strlen(text));
    free(text);
}

static void revcomp(char *input) {
    char table[128] = {0};
    for (int i = 0; letters[i]; i++)
        table[(int)letters[i]] = table[tolower(letters[i])] = pairs[i];
    while (*input) {
        char *seq = strchr(input, '\n') + 1;
        fwrite(input, 1, seq - input, stdout);
        char *end = seq;
        input = seq;
        while (*input && *input != '>') {
            if (*input != '\n') *end++ = table[(int)*input];
            input++;
        }
        int col = 0;
        while (end > seq) {
            putchar(*--end);
            if (++col % 60 == 0 || end == seq) putchar('\n');
        }
    }
}

typedef struct Entry {
    char *key;
    long count;
} Entry;

static void increment(Entry *map, const char *key) {
    unsigned hash = 5381;
    for (const char *p = key; *p; p++) hash = hash * 33 + *p;
    unsigned slot = hash % 8192;
    while (map[slot].key && strcmp(map[slot].key, key)) slot = (slot + 1) % 8192;
    if (!map[slot].key) map[slot].key = strdup(key);
    map[slot].count++;
}

static int by_key(const void *x, const void *y) {
    return strcmp(((const Entry *)x)->key, ((const Entry *)y)->key);
}

static void knucleotide(char *input) {
    char *seq = strchr(strstr(input, ">THREE"), '\n') + 1;
    long len = 0;
    for (char *p = seq; *p; p++)
        if (*p != '\n') seq[len++] = toupper(*p);
    for (int k = 1; k <= 2; k++) {
        Entry *map = calloc(8192, sizeof(Entry));
        char key[3] = {0};
        for (long i = 0; i <= len-k; i++) {
            memcpy(key, seq+i, k);
            increment(map, key);
        }
        int used = 0;
        for (int i = 0; i < 8192; i++)
            if (map[i].key) map[used++] = map[i];
        qsort(map, used, sizeof(Entry), by_key);
        for (int i = 0; i < used; i++) {
            printf("%s %ld\n", map[i].key, map[i].count);
            free(map[i].key);
        }
        free(map);
    }
    for (int j = 0; j < 5; j++) {
        long count = 0, k = strlen(queries[j]);
        for (long i = 0; i <= len-k; i++)
            if (seq[i] == 'G' && !memcmp(seq+i, queries[j], k)) count++;
        printf("%ld\t%s\n", count, queries[j]);
    }
}

static long words(char *input) {
    Entry *map = calloc(8192, sizeof(Entry));
    for (char *key = strtok(input, "\n"); key; key = strtok(NULL, "\n"))
        increment(map, key);
    long total = 0;
    for (int i = 0; i < 8192; i++) {
        total += map[i].count * map[i].count;
        free(map[i].key);
    }
    free(map);
    return total;
}

static long strings(long n) {
    size_t cap = 16, len = 0;
    char *text = malloc(cap);
    for (long i = 0; i < n; i++) {
        size_t size = i % 2 ? 3 : 8;
        if (len + size > cap) text = realloc(text, cap *= 2);
        memcpy(text+len, i % 2 ? "xyz" : "abcdefgh", size);
        len += size;
    }
    long total = 0;
    for (size_t i = 0; i < len; i += 7) total += text[i];
    free(text);
    return total;
}

static long lifetime(long n) {
    long *items[128], total = 0;
    for (long i = 0; i < n; i++) {
        for (long j = 0; j < 128; j++) {
            items[j] = malloc(sizeof(long));
            *items[j] = (128*i + j) % 97;
        }
        for (int j = 127; j >= 0; j--) {
            total += *items[j];
            free(items[j]);
        }
    }
    return total;
}

static long checksum(long *data, long n) {
    long total = 0;
    for (long i = 0; i < n; i++) total += data[i] * (i % 97 + 1);
    free(data);
    return total;
}

static long *values(long n) {
    long cap = 8, *data = malloc(cap * sizeof(long));
    for (long i = 0; i < n; i++) {
        if (i == cap) data = realloc(data, (cap *= 2) * sizeof(long));
        data[i] = i * 7919 % 65521;
    }
    return data;
}

static int compare(const void *x, const void *y) {
    return *(const long *)x - *(const long *)y;
}

static long graph(long n) {
    long *edges = malloc(n * sizeof(long)), *queue = malloc(n * sizeof(long));
    char *seen = calloc(n, 1);
    for (long i = 0; i < n; i++) edges[i] = (i * 7919 + 17) % n;
    long size = 1;
    queue[0] = 0;
    seen[0] = 1;
    for (long i = 0; i < size; i++) {
        long v = queue[i];
        for (int j = 0; j < 2; j++) {
            long next = j ? edges[v] : (v + 1) % n;
            if (!seen[next]) {
                seen[next] = 1;
                queue[size++] = next;
            }
        }
    }
    free(edges);
    free(seen);
    return checksum(queue, size);
}

static long matrix(long n) {
    long *data = values(n*n), *out = malloc(n*n * sizeof(long));
    for (long i = 0; i < n; i++)
        for (long j = 0; j < n; j++) {
            long sum = 0;
            for (long k = 0; k < n; k++) sum += data[i*n+k] * data[k*n+j];
            out[i*n+j] = sum % 65521;
        }
    free(data);
    return checksum(out, n*n);
}

static long parse_json(char *text, long n) {
    long *data = malloc(n * sizeof(long));
    if (*text++ != '[') abort();
    for (long i = 0; i < n; i++) {
        if (!isdigit(*text)) abort();
        data[i] = strtol(text, &text, 10);
        if (*text++ != (i == n-1 ? ']' : ',')) abort();
    }
    if (*text) abort();
    return checksum(data, n);
}

int main(int argc, char **argv) {
    const char *name = argv[1];
    long n = atol(argv[2]);
    if (!strcmp(name, "mandelbrot")) mandelbrot(n);
    else if (!strcmp(name, "pidigits")) pidigits(n);
    else if (!strcmp(name, "calls")) printf("%ld\n", fib(n));
    else if (!strcmp(name, "strings")) printf("%ld\n", strings(n));
    else if (!strcmp(name, "lifetime")) printf("%ld\n", lifetime(n));
    else if (!strcmp(name, "matrix")) printf("%ld\n", matrix(n));
    else if (!strcmp(name, "graph")) printf("%ld\n", graph(n));
    else if (!strcmp(name, "growth") || !strcmp(name, "sorting")) {
        long *data = values(n);
        if (!strcmp(name, "sorting")) qsort(data, n, sizeof(long), compare);
        printf("%ld\n", checksum(data, n));
    } else {
        const char *kind = !strcmp(name, "words") || !strcmp(name, "json") ? name : "dna";
        char *input = read_input(kind, n);
        if (!strcmp(name, "words")) printf("%ld\n", words(input));
        else if (!strcmp(name, "json")) printf("%ld\n", parse_json(input, n));
        else if (!strcmp(name, "knucleotide")) knucleotide(input);
        else if (!strcmp(name, "regexredux")) regexredux(input);
        else if (!strcmp(name, "revcomp")) revcomp(input);
        else return 1;
        free(input);
    }
}
