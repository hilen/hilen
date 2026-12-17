#include "ownership.c"

void hl_moved_locals_drop(Array moves) {
    Array_drop(moves, &table_I64_list);
}
