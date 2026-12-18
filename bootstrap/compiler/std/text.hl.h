#ifndef HILEN_TEXT_HL_H
#define HILEN_TEXT_HL_H
#include <stddef.h>
#include "text.h"

static inline TextView hilen_view(const char *bytes, size_t size) {
    return (TextView){bytes ? bytes : "", (int64_t)size};
}
#endif
