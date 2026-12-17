#include "parser.c"

typedef struct ParseToken {
    const char *word;
    size_t length;
    size_t start;
    size_t end;
    size_t line;
    size_t last_line;
    uint8_t kind;
} ParseToken;

bool hl_parse(const ParseToken *input, size_t count, void *context,
              void (*receive)(void *, uint8_t, int64_t, int64_t, const int64_t *, size_t)) {
    Array tokens = Array_new((int64_t)count, &table_Lexeme_list);
    for (size_t i = 0; i < count; i++) {
        const ParseToken *token = &input[i];
        ((Lexeme *)tokens.data)[i] = (Lexeme){
            .kind = (LexKind)token->kind,
            .start = { .offset = (int64_t)token->start, .line = (int64_t)token->line },
            .end = (int64_t)token->end,
            .last_line = (int64_t)token->last_line,
            .value = {{token->word, (int64_t)token->length}, 0},
        };
    }
    Result_SyntaxNode_list result = hilen_fn_compiler_parse_tokens(tokens);
    if (result.tag == RESULT_ERR) {
        Text_drop(result.as.Err.value_0);
        return false;
    }
    Array nodes = result.as.Ok.value_0;
    for (int64_t i = 0; i < nodes.count; i++) {
        const SyntaxNode *node = &((const SyntaxNode *)nodes.data)[i];
        receive(context, node->kind, node->token, node->end,
                (const int64_t *)node->parts.data, (size_t)node->parts.count);
    }
    Array_drop(nodes, &table_SyntaxNode_list);
    return true;
}
