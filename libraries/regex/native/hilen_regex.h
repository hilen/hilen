#ifndef HILEN_REGEX_H
#define HILEN_REGEX_H
#include <stdint.h>
typedef void *RegexHandle;
typedef void *MatchHandle;
RegexHandle hl_regex_compile(const char *pattern);
void hl_regex_retain(RegexHandle handle);
void hl_regex_free(RegexHandle handle);
const char *hl_regex_error(void);
MatchHandle hl_regex_find(RegexHandle handle, const char *input, int64_t start);
void hl_matches_free(MatchHandle handle);
int64_t hl_match_count(RegexHandle handle);
int64_t hl_match_offset(MatchHandle handle, int64_t index, bool end);
#endif
