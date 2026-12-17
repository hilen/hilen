#include "checker.c"

void hl_declarations_drop(Declarations *names) {
    Dictionary_drop(names->entries, &table_DeclarationKey_I64_dict);
}

void hl_define(Declarations *names, int64_t unit, const char *name, size_t length, int64_t index) {
    hilen_fn_compiler_compiler_Declarations_define(names, unit, Text_new(name, (int64_t)length), index);
}

int64_t hl_find(const Declarations *names, int64_t unit, const char *name, size_t length) {
    Text borrowed = {{name, (int64_t)length}, 0};
    return hilen_fn_compiler_compiler_Declarations_find(names, unit, borrowed);
}

Lookup hl_resolve(const Declarations *names, int64_t unit, const char *name, size_t length,
                  const uint64_t *libraries, size_t count) {
    Text borrowed = {{name, (int64_t)length}, 0};
    Array imports = {(unsigned char *)libraries, (int64_t)count, 0};
    return hilen_fn_compiler_compiler_Declarations_resolve(names, unit, borrowed, imports);
}

void hl_numbers_drop(NumberInference *numbers) {
    Array_drop(numbers->slots, &table_NumberSlot_list);
}

bool hl_literal_fits(NumberSpec target, uint64_t high, uint64_t low, bool negative) {
    unsigned __int128 magnitude = ((unsigned __int128)high << 64) | low;
    return hilen_fn_compiler_literal_fits(target, magnitude, negative);
}

int64_t hl_match_signature(const TypeTerm *terms, size_t count, int64_t *known, size_t slots,
                           bool has_result) {
    Array terms_view = {(unsigned char *)terms, (int64_t)count, 0};
    Array known_view = {(unsigned char *)known, (int64_t)slots, 0};
    TypeMatch result = hilen_fn_compiler_match_signature(terms_view, known_view, has_result);
    for (size_t i = 0; i < slots; i++) {
        known[i] = ((int64_t *)result.bindings.data)[i];
    }
    int64_t failure = result.failure;
    drop_TypeMatch(&result);
    return failure;
}

void hl_infer_templates(Array offsets, Array edges, Array seeds, int64_t *out) {
    Array found = hilen_fn_compiler_infer_templates(offsets, edges, seeds);
    for (int64_t i = 0; i < found.count; i++) {
        out[i] = ((int64_t *)found.data)[i];
    }
    Array_drop(found, &table_I64_list);
}

MethodChoice hl_choose_method(const char *name, size_t length, int64_t function, int64_t direct,
                              int64_t copied, bool is_copy, int64_t parent) {
    TextView borrowed = {name, (int64_t)length};
    return hilen_fn_compiler_choose_method(borrowed, function, direct, copied, is_copy, parent);
}

OperatorChoice hl_choose_operator(int64_t function, bool probe, bool binary,
                                  const OperatorCandidate *candidates, size_t count,
                                  const TypeTerm *terms, size_t length) {
    Array options = {(unsigned char *)candidates, (int64_t)count, 0};
    Array types = {(unsigned char *)terms, (int64_t)length, 0};
    return hilen_fn_compiler_choose_operator(function, probe, binary, options, types);
}

void hl_type_index_drop(TypeIndex *index) {
    Dictionary_drop(index->edges, &table_TypeEdge_I64_dict);
}

int64_t hl_intern(TypeIndex *index, int64_t family, const int64_t *parts, size_t count, int64_t next) {
    Array view = {(unsigned char *)parts, (int64_t)count, 0};
    return hilen_fn_compiler_compiler_TypeIndex_intern(index, family, view, next);
}

void hl_body_update_drop(BodyUpdate *update) {
    Array_drop(update->takes, &table_I64_list);
    Array_drop(update->mutates, &table_I64_list);
}

ArmPlan hl_plan_arms(int64_t count, const int64_t *arms, size_t length, int64_t target) {
    Array view = {(unsigned char *)arms, (int64_t)length, 0};
    return hilen_fn_compiler_plan_arms(count, view, target);
}

size_t hl_expression_reads(const ReadNode *nodes, size_t count, const int64_t *bindings,
                           size_t length, bool unique, int64_t *output) {
    Array tree = {(unsigned char *)nodes, (int64_t)count, 0};
    Array parameters = {(unsigned char *)bindings, (int64_t)length, 0};
    Array reads = hilen_fn_compiler_expression_reads(tree, parameters, unique);
    size_t used = (size_t)reads.count;
    for (size_t i = 0; i < used; i++) output[i] = ((int64_t *)reads.data)[i];
    Array_drop(reads, &table_I64_list);
    return used;
}

void hl_typed_function_drop(TypedFunction *function) {
    Array_drop(function->changed, &table_I64_list);
    Array_drop(function->mutates, &table_I64_list);
    Array_drop(function->taking, &table_I64_list);
    Array_drop(function->lent, &table_I64_list);
}

void hl_program_plan_drop(ProgramPlan *plan) {
    Array_drop(plan->compile_only, &table_I64_list);
    Array_drop(plan->closures, &table_I64_list);
}

bool hl_all_paths_leave(const BlockEnd *ends, size_t count) {
    Array view = {(unsigned char *)ends, (int64_t)count, 0};
    return hilen_fn_compiler_all_paths_leave(view);
}
