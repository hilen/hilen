#pragma once
#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>
#include <stdlib.h>
#include <string.h>

static pcre2_code *compile_pattern(const char *pattern) {
    int error;
    size_t offset;
    pcre2_code *code = pcre2_compile((PCRE2_SPTR)pattern, PCRE2_ZERO_TERMINATED,
                                    0, &error, &offset, NULL);
    if (!code) abort();
    return code;
}

int count_matches(const char *pattern, const char *text) {
    pcre2_code *code = compile_pattern(pattern);
    pcre2_match_data *data = pcre2_match_data_create_from_pattern(code, NULL);
    size_t offset = 0, length = strlen(text);
    int count = 0, rc;
    while ((rc = pcre2_match(code, (PCRE2_SPTR)text, length, offset, 0, data, NULL)) >= 0) {
        count++;
        offset = pcre2_get_ovector_pointer(data)[1];
    }
    if (rc != PCRE2_ERROR_NOMATCH) abort();
    pcre2_match_data_free(data);
    pcre2_code_free(code);
    return count;
}

char *substitute_all(const char *pattern, const char *replacement, const char *text) {
    pcre2_code *code = compile_pattern(pattern);
    size_t length = strlen(text), capacity = length * 2 + 1;
    char *result = (char *)malloc(capacity);
    int rc = pcre2_substitute(code, (PCRE2_SPTR)text, length, 0, PCRE2_SUBSTITUTE_GLOBAL,
                              NULL, NULL, (PCRE2_SPTR)replacement, PCRE2_ZERO_TERMINATED,
                              (PCRE2_UCHAR *)result, &capacity);
    if (rc < 0) abort();
    pcre2_code_free(code);
    return result;
}
