#include "hilen_desktop.h"
#if defined(__ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__)
#include <objc/message.h>
#include <objc/runtime.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

__asm__(".linker_option \"-framework\", \"Foundation\"");
__asm__(".linker_option \"-lobjc\"");
extern struct objc_class url_session_class __asm__("_OBJC_CLASS_$_NSURLSession");

typedef struct HilenPost {
    atomic_int refs;
    atomic_int status;
    id task;
    uint8_t *bytes;
    size_t size;
} HilenPost;

#define POST_GET(t, obj, method) ((t (*)(id, SEL))objc_msgSend)((id)(obj), sel_registerName(method))
#define POST_CALL(t, obj, method, arg) ((t (*)(id, SEL, id))objc_msgSend)((id)(obj), sel_registerName(method), arg)

static id post_string(const char *text) {
    return ((id (*)(id, SEL, const char *))objc_msgSend)((id)objc_getClass("NSString"),
        sel_registerName("stringWithUTF8String:"), text);
}

static id post_request(const char *url, const char *headers, const uint8_t *bytes, size_t size) {
    if (strncmp(url, "https://", 8) || strchr(headers, '\r')) return NULL;
    id address = POST_CALL(id, objc_getClass("NSURL"), "URLWithString:", post_string(url));
    if (!address) return NULL;
    id request = POST_CALL(id, objc_getClass("NSMutableURLRequest"), "requestWithURL:", address);
    POST_CALL(void, request, "setHTTPMethod:", post_string("POST"));
    ((void (*)(id, SEL, double))objc_msgSend)(request, sel_registerName("setTimeoutInterval:"), 10.0);
    char *copy = strdup(headers);
    if (!copy) return NULL;
    char *pos = copy, *line;
    bool valid = true;
    while ((line = strsep(&pos, "\n"))) {
        char *key = strsep(&line, ":");
        if (!line || !*key) {
            valid = false;
            break;
        }
        while (*line == ' ') ++line;
        ((void (*)(id, SEL, id, id))objc_msgSend)(request, sel_registerName("setValue:forHTTPHeaderField:"),
            post_string(line), post_string(key));
    }
    free(copy);
    if (!valid) return NULL;
    id data = ((id (*)(id, SEL, const void *, size_t))objc_msgSend)((id)objc_getClass("NSData"),
        sel_registerName("dataWithBytes:length:"), bytes, size);
    POST_CALL(void, request, "setHTTPBody:", data);
    return request;
}

static void post_release(HilenPost *post) {
    if (atomic_fetch_sub(&post->refs, 1) == 1) {
        free(post->bytes);
        free(post);
    }
}

HILEN_CALL HilenPost* hl_https_post(const char *url, const char *headers, const uint8_t *body, size_t count) {
    id pool = POST_GET(id, objc_getClass("NSAutoreleasePool"), "new");
    id request = post_request(url, headers, body, count);
    HilenPost *post = request ? calloc(1, sizeof(*post)) : NULL;
    if (post) {
        atomic_init(&post->refs, 2);
        atomic_init(&post->status, 0);
        void (^complete)(id, id, id) = ^(id data, id response, id error) {
            int status = error || !response ? -1 : (int)POST_GET(long, response, "statusCode");
            size_t size = POST_GET(size_t, data, "length");
            if (size && status > 0) {
                post->bytes = malloc(size);
                if (post->bytes) {
                    memcpy(post->bytes, POST_GET(const void *, data, "bytes"), size);
                    post->size = size;
                } else {
                    status = -1;
                }
            }
            atomic_store(&post->status, status ? status : -1);
            post_release(post);
        };
        id session = POST_GET(id, &url_session_class, "sharedSession");
        id task = ((id (*)(id, SEL, id, void (^)(id, id, id)))objc_msgSend)(session,
            sel_registerName("dataTaskWithRequest:completionHandler:"), request, complete);
        if (task) {
            post->task = POST_GET(id, task, "retain");
            POST_GET(void, task, "resume");
        } else {
            free(post);
            post = NULL;
        }
    }
    POST_GET(void, pool, "drain");
    return post;
}

HILEN_CALL int32_t hl_post_status(HilenPost *post) { return atomic_load(&post->status); }

HILEN_CALL const uint8_t* hl_post_body(HilenPost *post, size_t *count) {
    *count = post->size;
    return post->bytes;
}

HILEN_CALL void hl_post_drop(HilenPost *post) {
    if (!hl_post_status(post)) POST_GET(void, post->task, "cancel");
    POST_GET(void, post->task, "release");
    post_release(post);
}
#endif
