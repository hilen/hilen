typedef struct HlRegexPattern {
    atomic_int refs;
    regex_t compiled;
} HlRegexPattern;

const char* hl_regex_error(void) { return hilen_thread_error(); }

static void regex_error(int status) {
    const char* reason = messages;
    while (status > 0 && *reason) {
        reason += strlen(reason) + 1;
        status--;
    }
    hilen_set_thread_error(*reason ? reason : "regular expression error");
}

RegexHandle hl_regex_compile(const char* pattern) {
    HlRegexPattern* p = calloc(1, sizeof *p);
    if (!p) { regex_error(REG_ESPACE); return NULL; }
    int status = regcomp(&p->compiled, pattern, REG_EXTENDED);
    if (status) {
        regex_error(status);
        free(p);
        return NULL;
    }
    p->refs = 1;
    return p;
}

void hl_regex_retain(RegexHandle handle) {
    HlRegexPattern* p = handle;
    p->refs++;
}

void hl_regex_free(RegexHandle handle) {
    HlRegexPattern* p = handle;
    if (p->refs-- == 1) {
        regfree(&p->compiled);
        free(p);
    }
}

int64_t hl_match_count(RegexHandle handle) {
    HlRegexPattern* p = handle;
    return p->compiled.re_nsub + 1;
}

MatchHandle hl_regex_find(RegexHandle handle, const char* input, int64_t start) {
    HlRegexPattern* p = handle;
    size_t count = hl_match_count(p);
    regmatch_t* values = calloc(count, sizeof *values);
    if (!values) { regex_error(REG_ESPACE); return NULL; }
    int status = regexec(&p->compiled, input + start, count, values, start ? REG_NOTBOL : 0);
    if (status) {
        if (status == REG_NOMATCH) hilen_set_thread_error("");
        else regex_error(status);
        free(values);
        return NULL;
    }
    return values;
}

void hl_matches_free(MatchHandle handle) { free(handle); }

int64_t hl_match_offset(MatchHandle handle, int64_t index, bool end) {
    regmatch_t* values = handle;
    return end ? values[index].rm_eo : values[index].rm_so;
}
