#if defined(__APPLE__) && !defined(HILEN_CLIP_APPLE_H)
#define HILEN_CLIP_APPLE_H
#include <TargetConditionals.h>
#include <objc/message.h>
#include <objc/runtime.h>
#include <pthread.h>
#include <dispatch/dispatch.h>

__asm__(".linker_option \"-lobjc\"");
__asm__(".linker_option \"-framework\", \"Foundation\"");
#if TARGET_OS_IOS
__asm__(".linker_option \"-framework\", \"UIKit\"");
extern id UIImagePNGRepresentation(id image);
#else
__asm__(".linker_option \"-framework\", \"AppKit\"");
extern id const NSPasteboardTypeString;
#endif

#define CLIP_GET(obj, name) ((id (*)(id, SEL))objc_msgSend)((id)(obj), sel_registerName(name))
#define CLIP_CALL(ret, obj, name, arg) ((ret (*)(id, SEL, id))objc_msgSend)((id)(obj), sel_registerName(name), arg)

static id clip_string(const char *text) {
    return ((id (*)(id, SEL, const char *))objc_msgSend)((id)objc_getClass("NSString"),
        sel_registerName("stringWithUTF8String:"), text);
}

static id clip_board(void) {
#if TARGET_OS_IOS
    return CLIP_GET(objc_getClass("UIPasteboard"), "generalPasteboard");
#else
    return CLIP_GET(objc_getClass("NSPasteboard"), "generalPasteboard");
#endif
}

static id clip_data(const void *bytes, size_t size) {
    return ((id (*)(id, SEL, const void *, size_t))objc_msgSend)((id)objc_getClass("NSData"),
        sel_registerName("dataWithBytes:length:"), bytes, size);
}

static bool clip_put(id board, int kind, const uint8_t *bytes, size_t size) {
    if (!board) return false;
    id value;
    if (kind == CLIP_FILES) {
        value = CLIP_GET(objc_getClass("NSMutableArray"), "array");
        for (size_t i = 0; i < size; i += strlen((const char *)bytes + i) + 1) {
            if (bytes[i] != '/') return false;
            id path = clip_string((const char *)bytes + i);
            if (!path) return false;
            id url = CLIP_CALL(id, objc_getClass("NSURL"), "fileURLWithPath:", path);
            if (!url) return false;
            CLIP_CALL(void, value, "addObject:", url);
        }
    } else {
        value = clip_data(bytes, size);
    }
    if (!value) return false;
    id type = clip_string("public.png");
#if TARGET_OS_IOS
    if (kind == CLIP_TEXT) type = clip_string("public.utf8-plain-text");
    if (kind == CLIP_FILES) CLIP_CALL(void, board, "setURLs:", value);
    else ((void (*)(id, SEL, id, id))objc_msgSend)(board, sel_registerName("setData:forPasteboardType:"), value, type);
    return true;
#else
    if (kind == CLIP_TEXT) type = NSPasteboardTypeString;
    ((long (*)(id, SEL))objc_msgSend)(board, sel_registerName("clearContents"));
    if (kind == CLIP_FILES) return CLIP_CALL(BOOL, board, "writeObjects:", value);
    return ((BOOL (*)(id, SEL, id, id))objc_msgSend)(board, sel_registerName("setData:forType:"), value, type);
#endif
}

static bool clip_get(id board, int kind, ClipboardData *data) {
    if (!board) return false;
    if (kind == CLIP_FILES) {
#if TARGET_OS_IOS
        id urls = CLIP_GET(board, "URLs");
#else
        id classes = CLIP_CALL(id, objc_getClass("NSArray"), "arrayWithObject:", (id)objc_getClass("NSURL"));
        id urls = ((id (*)(id, SEL, id, id))objc_msgSend)(board,
            sel_registerName("readObjectsForClasses:options:"), classes, nil);
#endif
        size_t count = ((size_t (*)(id, SEL))objc_msgSend)(urls, sel_registerName("count"));
        for (size_t i = 0; i < count; i++) {
            id url = ((id (*)(id, SEL, size_t))objc_msgSend)(urls, sel_registerName("objectAtIndex:"), i);
            if (!((BOOL (*)(id, SEL))objc_msgSend)(url, sel_registerName("isFileURL"))) continue;
            const char *path = ((const char *(*)(id, SEL))objc_msgSend)(CLIP_GET(url, "path"), sel_registerName("UTF8String"));
            if (!path || !clip_append(data, path, strlen(path) + 1)) return false;
        }
        return data->size != 0;
    }
    id value;
    if (kind == CLIP_TEXT) {
#if TARGET_OS_IOS
        id string = CLIP_GET(board, "string");
#else
        id string = CLIP_CALL(id, board, "stringForType:", NSPasteboardTypeString);
#endif
        value = ((id (*)(id, SEL, size_t))objc_msgSend)(string, sel_registerName("dataUsingEncoding:"), 4);
    } else {
#if TARGET_OS_IOS
        value = CLIP_CALL(id, board, "dataForPasteboardType:", clip_string("public.png"));
        if (!value) {
            id image = CLIP_GET(board, "image");
            if (image) value = UIImagePNGRepresentation(image);
        }
#else
        value = CLIP_CALL(id, board, "dataForType:", clip_string("public.png"));
        if (!value) {
            id tiff = CLIP_CALL(id, board, "dataForType:", clip_string("public.tiff"));
            if (!tiff) return false;
            id rep = CLIP_CALL(id, objc_getClass("NSBitmapImageRep"), "imageRepWithData:", tiff);
            value = ((id (*)(id, SEL, size_t, id))objc_msgSend)(rep,
                sel_registerName("representationUsingType:properties:"), 4, CLIP_GET(objc_getClass("NSDictionary"), "dictionary"));
        }
#endif
    }
    if (!value) return false;
    const void *bytes = ((const void *(*)(id, SEL))objc_msgSend)(value, sel_registerName("bytes"));
    size_t count = ((size_t (*)(id, SEL))objc_msgSend)(value, sel_registerName("length"));
    return clip_append(data, bytes, count);
}

static bool clip_load(int kind, ClipboardData *data) {
    if (!pthread_main_np()) {
#if TARGET_OS_IOS
        __block bool result;
        dispatch_sync(dispatch_get_main_queue(), ^{ result = clip_load(kind, data); });
        return result;
#else
        return false;
#endif
    }
    id pool = CLIP_GET(objc_getClass("NSAutoreleasePool"), "new");
    bool ok = clip_get(clip_board(), kind, data);
    ((void (*)(id, SEL))objc_msgSend)(pool, sel_registerName("drain"));
    return ok;
}

static bool clip_store(int kind, const uint8_t *bytes, size_t size) {
    if (!pthread_main_np()) {
#if TARGET_OS_IOS
        __block bool result;
        dispatch_sync(dispatch_get_main_queue(), ^{ result = clip_store(kind, bytes, size); });
        return result;
#else
        return false;
#endif
    }
    id pool = CLIP_GET(objc_getClass("NSAutoreleasePool"), "new");
    bool ok = clip_put(clip_board(), kind, bytes, size);
    ((void (*)(id, SEL))objc_msgSend)(pool, sel_registerName("drain"));
    return ok;
}

#undef CLIP_CALL
#undef CLIP_GET
#endif
