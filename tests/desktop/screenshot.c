#include "../../std/screenshot.c"
#include <assert.h>

int main(void) {
    assert((id)&shareable_content == (id)objc_getClass("SCShareableContent"));
    assert(objc_getClass("SCScreenshotManager"));
    uint8_t bytes[]={255,0,0,255,0,128,0,128,0,0,255,255,0,0,0,0};
    CGColorSpaceRef rgb=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx=CGBitmapContextCreate(bytes,2,2,8,8,rgb,
        kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
    CGImageRef image=CGBitmapContextCreateImage(ctx);
    ShotPixels *p=shot_convert(image,1,1);
    assert(p && p->w==2 && p->h==2 && p->pw==1 && p->ph==1);
    assert(p->bytes[0]==255 && p->bytes[5]==255 && p->bytes[7]==128);
    assert(p->bytes[10]==255 && p->bytes[15]==0);
    shot_free(p);
    CGImageRelease(image);
    CGContextRelease(ctx);
    CGColorSpaceRelease(rgb);
}
