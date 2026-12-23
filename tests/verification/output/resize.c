#define main example_main
#include "consumer.c"
#undef main
#include <assert.h>

static void check_resize(int branch, bool shared, bool nested) {
    int64_t before = hilen_live;
    Text first = Text_new("a", 1);
    Text last = shared ? first : Text_new("hello", 5);
    if (shared) Text_retain(last);
    Text expected[] = {first, h_text("abc"), h_text(""), last};
    Array *words = h_list_of(expected, 4, sizeof(Text));
    int64_t sizes[] = {4, 17, 128, 5, 8192, 4, 4};
    for (size_t step = 0; step < sizeof sizes / sizeof *sizes; step++) {
        Array_resize(words, sizes[step], sizeof(Text));
        assert(words->count == 4 && words->capacity == sizes[step]);
        assert((uintptr_t)words->data % alignof(Text) == 0);
        for (int64_t i = 0; i < words->count; i++) {
            Text item = ((Text *)words->data)[i];
            assert(item.view.bytes == expected[i].view.bytes);
            assert(item.view.length == expected[i].view.length);
            assert(item.owner == expected[i].owner);
            if (item.owner) assert(item.owner->refs == (shared ? 2 : 1));
        }
    }
    int64_t skip = branch == 1 ? 1 : -1;
    int64_t stop = branch == 2 ? 1 : -1;
    int64_t leave = branch == 3 ? 1 : -1;
    int64_t fail = branch == 4 ? 1 : -1;
    Result_2 result;
    if (nested) {
        Array *rows = h_list(Array *, words);
        result = walk_rows(rows, skip, stop, leave, fail);
    } else {
        result = walk(words, skip, stop, leave, fail);
    }
    assert(result.tag == (branch == 4 ? RESULT_ERR : RESULT_OK));
    h_drop_Result_2(result);
    assert(hilen_live == before);
}

int main(void) {
    for (int branch = 0; branch < 5; branch++) {
        check_resize(branch, false, false);
        check_resize(branch, true, false);
        check_resize(branch, false, true);
        check_resize(branch, true, true);
    }
    return 0;
}
