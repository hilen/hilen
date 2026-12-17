#include "construct.c"

int64_t hl_field_index(Array names, const char *name, size_t length) {
    TextView wanted = {name, (int64_t)length};
    return hilen_fn_compiler_field_index(names, wanted);
}

void hl_literal_plan_drop(LiteralPlan *plan) {
    drop_LiteralPlan(plan);
}

void hl_literal_parts_drop(Array parts) {
    Array_drop(parts, &table_I64_list);
}
