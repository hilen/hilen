// The embedded compiler links the runtime directly without the standard library wrappers.
#define hilen_op_Text_eq_Text Text_eq
#define hilen_op_Text_lt_Text Text_lt
#include "evaluate.c"

void hl_evaluate(const FoldTerm *terms, size_t count, FoldValue *output) {
    Array view = {(unsigned char *)terms, (int64_t)count, 0};
    *output = hilen_fn_compiler_evaluate(view);
}

void hl_fold_drop(FoldValue *output) {
    Text_drop(output->text);
}

void hl_constant_integer(uint64_t high, uint64_t low, int64_t width, bool sign, __int128 *output) {
    unsigned __int128 bits = ((unsigned __int128)high << 64) | low;
    *output = hilen_fn_compiler_constant_integer((__int128)bits, width, sign);
}
