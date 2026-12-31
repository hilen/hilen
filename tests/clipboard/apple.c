#include "../../std/clipboard.c"
#include <assert.h>
#include <stdio.h>

static void roundtrip(id board, int kind, const char *bytes, size_t size) {
    ClipboardData result = {0};
    assert(clip_put(board, kind, (const uint8_t *)bytes, size));
    assert(clip_get(board, kind, &result));
    assert(result.size == size && !memcmp(result.bytes, bytes, size));
    free(result.bytes);
}

int main(void) {
    id board = ((id (*)(id, SEL))objc_msgSend)((id)objc_getClass("NSPasteboard"), sel_registerName("pasteboardWithUniqueName"));
    assert(objc_getClass("NSPasteboard"));
    if (!board) {
        fprintf(stderr, "private pasteboard unavailable\n");
        return 77;
    }
    const char paths[] = "/tmp/a b#1%\0/tmp/日本語.png";
    roundtrip(board, CLIP_TEXT, "Žąsis 🙂", strlen("Žąsis 🙂"));
    roundtrip(board, CLIP_FILES, paths, sizeof(paths));
    roundtrip(board, CLIP_PNG, "\x89PNG\r\n\x1a\n\0", 9);
    ((void (*)(id, SEL))objc_msgSend)(board, sel_registerName("releaseGlobally"));
}
