#include "../../std/clipboard.c"
#include <assert.h>

static bool parse(ClipboardData *data, const char *uris) {
    return clip_paths(data, (const uint8_t *)uris, strlen(uris));
}

#ifdef CLIP_VIDEO

static void exchange(void) {
    assert(hl_clip_write(CLIP_TEXT, NULL, 0));
    ClipboardData *text = hl_clip_read(CLIP_TEXT);
    assert(text && !text->size);
    hl_clip_free(text);
    uint8_t bytes[300000];
    memset(bytes, 'a', sizeof(bytes));
    assert(hl_clip_write(CLIP_TEXT, bytes, sizeof(bytes)));
    text = hl_clip_read(CLIP_TEXT);
    assert(text && text->size == sizeof(bytes) && !memcmp(text->bytes, bytes, sizeof(bytes)));
    hl_clip_free(text);
}
#endif

int main(void) {
#ifdef CLIP_VIDEO
    exchange();
#endif
    const uint8_t paths[] = "/tmp/a b#1%\0/tmp/日本語\n.png";
    ClipboardData encoded = {0}, decoded = {0};
    assert(clip_uris(&encoded, paths, sizeof(paths)));
    assert(clip_paths(&decoded, encoded.bytes, encoded.size));
    assert(decoded.size == sizeof(paths) && !memcmp(decoded.bytes, paths, sizeof(paths)));
    decoded.size = 0;
    assert(parse(&decoded, "# items\r\nfile://remote/a\nhttps://example.org\nfile://localhost/a%2bb"));
    assert(decoded.size == 5 && !memcmp(decoded.bytes, "/a+b", 5));
    decoded.size = 0;
    assert(!parse(&decoded, "file:///a%00b"));
    assert(!parse(&decoded, "file:///a%0"));
    assert(!parse(&decoded, "file:///a%zz"));
    assert(!clip_uris(&encoded, (const uint8_t *)"relative", 9));
    free(encoded.bytes);
    free(decoded.bytes);
}
