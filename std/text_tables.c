#include "hilen_machine.h"
#include "text_data.h"
#include <string.h>

HILEN_CALL int64_t hl_char_properties(int64_t code) {
    size_t lo = 0, hi = sizeof properties / sizeof *properties / 2;
    while (lo + 1 < hi) {
        size_t mid = (lo + hi) / 2;
        if (properties[2 * mid] > code) hi = mid;
        else lo = mid;
    }
    return properties[2 * lo + 1];
}

HILEN_CALL int64_t hl_decomposition(int64_t index) {
    return (uint64_t)index < sizeof decomposition / sizeof *decomposition ? decomposition[index] : 0;
}

HILEN_CALL int64_t hl_composition(int64_t first, int64_t second) {
    size_t lo = 0, hi = sizeof compositions / sizeof *compositions / 3;
    while (lo < hi) {
        size_t mid = (lo + hi) / 2;
        const int32_t *pair = compositions + 3 * mid;
        if (pair[0] == first && pair[1] == second) return pair[2];
        if (pair[0] < first || (pair[0] == first && pair[1] < second)) lo = mid + 1;
        else hi = mid;
    }
    return -1;
}

HILEN_CALL int64_t hl_zone_id(const char *name) {
    size_t lo = 0, hi = sizeof zone_names / sizeof *zone_names;
    while (lo < hi) {
        size_t mid = (lo + hi) / 2;
        int order = strcmp(zone_names[mid], name);
        if (!order) return (int64_t)mid;
        if (order < 0) lo = mid + 1;
        else hi = mid;
    }
    return -1;
}

HILEN_CALL int64_t hl_zone_field(int64_t id, int64_t field) {
    if ((uint64_t)id >= sizeof zone_names / sizeof *zone_names || (uint64_t)field >= 5) return -1;
    return zone_records[id * 5 + field];
}

HILEN_CALL int64_t hl_zone_change(int64_t index) {
    return (uint64_t)index < sizeof transitions / sizeof *transitions ? transitions[index] : 0;
}

HILEN_CALL int64_t hl_zone_offset(int64_t index) {
    return (uint64_t)index < sizeof offsets / sizeof *offsets ? offsets[index] : 0;
}
