#include "macho.c"

typedef void (*ReceiveText)(void *, const char *, size_t);

bool hl_link_symbols(Array objects, void *context, ReceiveText receive) {
    Result_Text_list result = hilen_fn_compiler_link_symbols(objects);
    if (result.tag == RESULT_ERR) {
        Text error = result.as.Err.value_0;
        receive(context, error.view.bytes, (size_t)error.view.length);
        Text_drop(error);
        return false;
    }
    Array names = result.as.Ok.value_0;
    for (int64_t i = 0; i < names.count; i++) {
        TextView name = ((const Text *)names.data)[i].view;
        receive(context, name.bytes, (size_t)name.length);
    }
    Array_drop(names, &table_Text_list);
    return true;
}

void hl_list_text(const char *target, size_t length, Array names, void *context, ReceiveText receive) {
    TextView view = {target, (int64_t)length};
    Text text = hilen_fn_compiler_list_text(view, names);
    receive(context, text.view.bytes, (size_t)text.view.length);
    Text_drop(text);
}
