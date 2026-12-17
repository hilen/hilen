#include "hilen_regex.h"
#include <regex.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

typedef struct Pattern {
    atomic_int refs;
    regex_t compiled;
} Pattern;

static thread_local char error[256];

const char *hl_regex_error(void) { return error; }

RegexHandle hl_regex_compile(const char *pattern) {
    Pattern *p = calloc(1, sizeof *p);
    if (!p) { strcpy(error, "allocation failed"); return NULL; }
    int status = regcomp(&p->compiled, pattern, REG_EXTENDED);
    if (status) {
        regerror(status, &p->compiled, error, sizeof error);
        free(p);
        return NULL;
    }
    p->refs = 1;
    return p;
}

void hl_regex_retain(RegexHandle handle) {
    Pattern *p = handle;
    p->refs++;
}

void hl_regex_free(RegexHandle handle) {
    Pattern *p = handle;
    if (p->refs-- == 1) {
        regfree(&p->compiled);
        free(p);
    }
}

int64_t hl_match_count(RegexHandle handle) {
    Pattern *p = handle;
    return p->compiled.re_nsub + 1;
}

MatchHandle hl_regex_find(RegexHandle handle, const char *input, int64_t start) {
    Pattern *p = handle;
    size_t count = hl_match_count(p);
    regmatch_t *values = calloc(count, sizeof *values);
    if (!values) { strcpy(error, "allocation failed"); return NULL; }
    int status = regexec(&p->compiled, input + start, count, values, start ? REG_NOTBOL : 0);
    if (status) {
        error[0] = 0;
        if (status != REG_NOMATCH) regerror(status, &p->compiled, error, sizeof error);
        free(values);
        return NULL;
    }
    return values;
}

void hl_matches_free(MatchHandle handle) { free(handle); }

int64_t hl_match_offset(MatchHandle handle, int64_t index, bool end) {
    regmatch_t *values = handle;
    return end ? values[index].rm_eo : values[index].rm_so;
}
