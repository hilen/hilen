#include "hilen_desktop.h"
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
#include <stdlib.h>
#include <math.h>

typedef struct ShotDisplay {
    int64_t id,x,y,w,h,primary;
    double scale;
} ShotDisplay;
typedef struct ShotList {
    ShotDisplay *items;
    size_t count;
} ShotList;
typedef struct ShotPixels {
    int64_t w,h;
    double pw,ph;
    uint8_t bytes[];
} ShotPixels;

static _Thread_local const char *shot_problem;
HILEN_CALL const char* shot_error(void) { return shot_problem; }
static bool shot_fail(const char *msg) { shot_problem=msg; return false; }
HILEN_CALL void shot_free_list(ShotList *l) { free(l->items); free(l); }
HILEN_CALL void shot_free(ShotPixels *p) { free(p); }
HILEN_CALL int64_t shot_count(ShotList *l) { return l->count; }
HILEN_CALL int64_t shot_attr(ShotList *l,int64_t i,int32_t field) {
    ShotDisplay d=l->items[i];
    int64_t values[]={d.id,d.x,d.y,d.w,d.h,d.primary};
    return values[field];
}
HILEN_CALL double shot_scale(ShotList *l,int64_t i) { return l->items[i].scale; }
HILEN_CALL int64_t shot_width(ShotPixels *p) { return p->w; }
HILEN_CALL int64_t shot_height(ShotPixels *p) { return p->h; }
HILEN_CALL double shot_wide(ShotPixels *p) { return p->pw; }
HILEN_CALL double shot_high(ShotPixels *p) { return p->ph; }
HILEN_CALL const uint8_t* shot_bytes(ShotPixels *p,size_t *count) {
    *count=p->w*p->h*4;
    return p->bytes;
}
static bool shot_add(ShotList *l,ShotDisplay d) {
    ShotDisplay *next=realloc(l->items,(l->count+1)*sizeof(d));
    if (!next) return shot_fail("out of memory listing displays");
    l->items=next;
    next[l->count++]=d;
    if (d.primary) { next[l->count-1]=next[0]; next[0]=d; }
    return true;
}
static bool shot_size(int64_t w,int64_t h) {
    return w>0 && h>0 && w<=INT32_MAX/4/h;
}
static ShotPixels *shot_new(int64_t w,int64_t h,double pw,double ph) {
    if (!shot_size(w,h)) { shot_fail("empty image or over 2 GB"); return NULL; }
    ShotPixels *p=calloc(1,sizeof(*p)+w*h*4);
    if (!p) { shot_fail("out of memory capturing pixels"); return NULL; }
    p->w=w; p->h=h; p->pw=pw; p->ph=ph;
    return p;
}

#if defined(__ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__)
#include <CoreGraphics/CoreGraphics.h>
#include <dispatch/dispatch.h>
#include <objc/message.h>
#include <objc/runtime.h>
__asm__(".linker_option \"-framework\", \"ScreenCaptureKit\"");
__asm__(".linker_option \"-framework\", \"CoreGraphics\"");
__asm__(".linker_option \"-lobjc\"");

HILEN_CALL bool shot_access(bool ask) {
    if (CGPreflightScreenCaptureAccess() || (ask && CGRequestScreenCaptureAccess())) return true;
    return shot_fail("allow Screen Recording in Mac Privacy and Security settings and restart the app");
}

static bool shot_enumerate(ShotList *l) {
    uint32_t n=0;
    if (CGGetActiveDisplayList(0,NULL,&n) || !n) return shot_fail("no active Mac displays");
    CGDirectDisplayID *ids=calloc(n,sizeof(*ids));
    if (!ids) return shot_fail("out of memory");
    if (CGGetActiveDisplayList(n,ids,&n)) { free(ids); return shot_fail("cannot list Mac displays"); }
    for (uint32_t i=0;i<n;++i) {
        CGRect r=CGDisplayBounds(ids[i]);
        CGDisplayModeRef mode=CGDisplayCopyDisplayMode(ids[i]);
        if (!mode) { free(ids); return shot_fail("Mac display disconnected"); }
        double scale=(double)CGDisplayModeGetPixelWidth(mode)/CGDisplayModeGetWidth(mode);
        CGDisplayModeRelease(mode);
        ShotDisplay d={ids[i],r.origin.x,r.origin.y,r.size.width,r.size.height,
            ids[i]==CGMainDisplayID(),scale};
        if (!shot_add(l,d)) { free(ids); return false; }
    }
    free(ids);
    return true;
}

static ShotPixels *shot_convert(CGImageRef image,double pw,double ph) {
    size_t w=CGImageGetWidth(image),h=CGImageGetHeight(image);
    ShotPixels *p=shot_new(w,h,pw,ph);
    if (!p) return NULL;
    CGColorSpaceRef rgb=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx=CGBitmapContextCreate(p->bytes,w,h,8,w*4,rgb,
        kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
    CGColorSpaceRelease(rgb);
    if (!ctx) { free(p); shot_fail("cannot convert Mac screenshot to RGBA"); return NULL; }
    CGContextDrawImage(ctx,CGRectMake(0,0,w,h),image);
    CGContextRelease(ctx);
    for (size_t i=0;i<w*h*4;i+=4) {
        int alpha=p->bytes[i+3];
        if (alpha && alpha<255) for (int j=0;j<3;j++)
            p->bytes[i+j]=(uint8_t)((p->bytes[i+j]*255+alpha/2)/alpha);
    }
    return p;
}

extern struct objc_class shareable_content __asm__("_OBJC_CLASS_$_SCShareableContent");

#define SC_GET(t,obj,s) ((t (*)(id,SEL))objc_msgSend)((id)(obj),sel_registerName(s))
#define SC_SET(t,obj,s,value) ((void (*)(id,SEL,t))objc_msgSend)(obj,sel_registerName(s),value)

static id shot_filter(id content,int64_t target,bool window) {
    id items=SC_GET(id,content,window?"windows":"displays");
    unsigned long count=SC_GET(unsigned long,items,"count");
    for (unsigned long i=0;i<count;i++) {
        id item=((id (*)(id,SEL,unsigned long))objc_msgSend)(items,sel_registerName("objectAtIndex:"),i);
        if (SC_GET(uint32_t,item,window?"windowID":"displayID")!=target) continue;
        id filter=SC_GET(id,objc_getClass("SCContentFilter"),"alloc");
        if (window) return ((id (*)(id,SEL,id))objc_msgSend)(filter,
            sel_registerName("initWithDesktopIndependentWindow:"),item);
        return ((id (*)(id,SEL,id,id))objc_msgSend)(filter,
            sel_registerName("initWithDisplay:excludingWindows:"),item,SC_GET(id,objc_getClass("NSArray"),"array"));
    }
    return NULL;
}

HILEN_CALL ShotPixels* shot_take(int64_t target,bool window) {
    id manager=(id)objc_getClass("SCScreenshotManager");
    if (!manager) { shot_fail("screen capture needs macOS 14 or later"); return NULL; }
    if (!shot_access(false)) return NULL;
    dispatch_group_t group=dispatch_group_create();
    dispatch_group_enter(group);
    __block CGImageRef result=NULL;
    __block CGSize points={0};
    __block const char *failure="Mac capture failed or content is protected";
    void (^content_ready)(id,id)=^(id content,id error) {
        id filter=shot_filter(content,target,window);
        if (!filter) {
            failure=error?"cannot query shareable Mac content":"window or display is no longer available";
            dispatch_group_leave(group);
            return;
        }
#ifdef __x86_64__
        CGRect rect;
        ((void (*)(CGRect *,id,SEL))objc_msgSend_stret)(&rect,filter,sel_registerName("contentRect"));
        points=rect.size;
#else
        points=SC_GET(CGRect,filter,"contentRect").size;
#endif
        float scale=SC_GET(float,filter,"pointPixelScale");
        id config=SC_GET(id,objc_getClass("SCStreamConfiguration"),"new");
        SC_SET(size_t,config,"setWidth:",llround(points.width*scale));
        SC_SET(size_t,config,"setHeight:",llround(points.height*scale));
        SC_SET(BOOL,config,"setShowsCursor:",NO);
        SC_SET(BOOL,config,"setIgnoreShadowsSingleWindow:",YES);
        void (^ready)(CGImageRef,id)=^(CGImageRef image,id problem) {
            if (image && !problem) result=CGImageRetain(image);
            dispatch_group_leave(group);
        };
        ((void (*)(id,SEL,id,id,void (^)(CGImageRef,id)))objc_msgSend)(manager,
            sel_registerName("captureImageWithFilter:configuration:completionHandler:"),filter,config,ready);
        SC_GET(void,config,"release");
        SC_GET(void,filter,"release");
    };
    SC_SET(void (^)(id,id),(id)&shareable_content,
        "getShareableContentWithCompletionHandler:",content_ready);
    if (dispatch_group_wait(group,dispatch_time(DISPATCH_TIME_NOW,10*NSEC_PER_SEC))) {
        dispatch_group_notify(group,dispatch_get_global_queue(0,0),^{
            if (result) CGImageRelease(result);
        });
        dispatch_release(group);
        shot_fail("Mac capture timed out");
        return NULL;
    }
    dispatch_release(group);
    if (!result) { shot_fail(failure); return NULL; }
    ShotPixels *p=shot_convert(result,points.width,points.height);
    CGImageRelease(result);
    return p;
}
#undef SC_GET
#undef SC_SET
#else
HILEN_CALL bool shot_access(bool ask) { return shot_fail("screen capture unavailable"); }
static bool shot_enumerate(ShotList *list) { return shot_fail("display list unavailable"); }
HILEN_CALL ShotPixels* shot_take(int64_t target,bool window) {
    shot_fail("screen capture unavailable");
    return NULL;
}
#endif


HILEN_CALL ShotList* shot_list(void) {
    shot_problem=NULL;
    ShotList *l=calloc(1,sizeof(*l));
    if (!l) { shot_fail("out of memory"); return NULL; }
    if (!shot_enumerate(l) || !l->count) {
        if (!l->count && !shot_problem) shot_fail("no active displays");
        shot_free_list(l);
        return NULL;
    }
    return l;
}
