#include "lexer.c"

typedef struct ScanEvent {
    const char *text;
    size_t length;
    size_t start;
    size_t end;
    size_t line;
    size_t column;
    size_t last_line;
    uint64_t low;
    uint64_t high;
    double real;
    uint8_t kind;
} ScanEvent;

void hl_scan(const char *source, size_t length, void *context,
             void (*receive)(void *, const ScanEvent *)) {
    Array tokens = hilen_fn_compiler_scan(Text_new(source, (int64_t)length));
    for (int64_t i = 0; i < tokens.count; i++) {
        const Lexeme *token = &((const Lexeme *)tokens.data)[i];
        ScanEvent event = {
            .text = token->value.view.bytes,
            .length = (size_t)token->value.view.length,
            .start = (size_t)token->start.offset,
            .end = (size_t)token->end,
            .line = (size_t)token->start.line,
            .column = (size_t)token->start.column,
            .last_line = (size_t)token->last_line,
            .low = (uint64_t)token->whole,
            .high = (uint64_t)(token->whole >> 64),
            .real = token->real,
            .kind = token->kind,
        };
        receive(context, &event);
    }
    Array_drop(tokens, &table_Lexeme_list);
}
