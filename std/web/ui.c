#include "gpu.h"
#include <stdlib.h>
#include "time.h"

#define IMPORT(name) __attribute__((import_module("hilen_ui"), import_name(#name)))
#define UI(type, name, params, args) \
    IMPORT(name) type browser_##name params; \
    type hl_##name params { return browser_##name args; }

typedef void *Handle;

UI(Handle, video_open, (const char *path, int track), (path,track))
UI(void, video_retain, (Handle clip), (clip))
UI(void, video_drop, (Handle clip), (clip))
UI(double, video_info, (Handle clip, int field), (clip,field))
UI(Handle, video_frame, (Handle clip, int64_t index, int w, int h), (clip,index,w,h))
UI(Handle, playback_new, (double volume), (volume))
UI(void, playback_drop, (Handle sound), (sound))
UI(bool, playback_append, (Handle sound, Handle clip, double start, double end), (sound,clip,start,end))
UI(bool, playback_start, (Handle sound), (sound))
UI(double, playback_time, (Handle sound), (sound))
UI(void, media_set, (const char *title, const char *artist, const char *album, double duration), (title,artist,album,duration))
UI(void, media_playback, (bool playing, double position), (playing,position))
UI(void, media_command, (int kind, double position), (kind,position))
UI(int, media_next, (void), ())
UI(double, media_take, (void), ())
UI(bool, media_matches, (const char *title, double duration, double position, bool playing), (title,duration,position,playing))
UI(void, media_clear, (void), ())
UI(bool, media_empty, (void), ())
UI(void, camera_drop, (Handle camera), (camera))
IMPORT(camera_open) Handle browser_camera_open(char *error, size_t capacity);
IMPORT(camera_next) Handle browser_camera_next(Handle camera, char *error, size_t capacity);

static thread_local char camera_error[256] = {0};
Handle hl_camera_open(void) { return browser_camera_open(camera_error, sizeof camera_error); }
Handle hl_camera_next(Handle camera) { return browser_camera_next(camera, camera_error, sizeof camera_error); }
const char *hl_camera_error(void) { return camera_error; }
const char *hl_video_decoder(Handle clip) { return "HTMLVideoElement"; }
bool hl_image_same(Handle first, Handle second) { return first == second; }

UI(Handle, events_new, (Handle window), (window))
UI(void, events_drop, (Handle events), (events))
UI(int, events_next, (Handle events), (events))
UI(float, events_coord, (Handle events, bool y), (events,y))
UI(float, events_motion, (Handle events, bool y), (events,y))
UI(bool, events_modifier, (Handle events, int key), (events,key))
UI(bool, events_cursor, (Handle events, int icon), (events,icon))
UI(bool, events_mouse, (Handle events, bool captured, bool hidden), (events,captured,hidden))
UI(void, screen_active, (bool active), (active))
UI(bool, screen_acquire, (void), ())
UI(void, screen_release, (void), ())
UI(bool, screen_awake, (void), ())
IMPORT(events_key) void browser_events_key(Handle events, bool physical, char *out, size_t size);

const char *hl_events_key(Handle events, bool physical) {
    static thread_local char names[2][128] = {0};
    browser_events_key(events, physical, names[physical], sizeof names[0]);
    return names[physical];
}

IMPORT(events_file) void browser_events_file(Handle events, char *out, size_t size);
IMPORT(events_pick) bool browser_events_pick(Handle events, char *out, size_t size, char *error, size_t capacity);
IMPORT(events_copy) bool browser_events_copy(Handle events, const uint8_t *data, size_t count, bool image, char *error, size_t capacity);

static thread_local char event_error[256] = {0};
static thread_local char event_path[4096] = {0};

const char *hl_events_file(Handle events) {
    browser_events_file(events, event_path, sizeof event_path);
    return event_path;
}

const char *hl_events_pick(Handle events) {
    if (!browser_events_pick(events, event_path, sizeof event_path, event_error, sizeof event_error)) return "";
    return event_path;
}

bool hl_events_copy(Handle events, const uint8_t *data, size_t count, bool image) {
    return browser_events_copy(events, data, count, image, event_error, sizeof event_error);
}

const char *hl_events_problem(void) { return event_error; }

UI(bool, font_fallback, (const uint8_t *data, size_t count), (data,count))
UI(void, system_fallback, (bool enabled), (enabled))
UI(bool, emoji_fallback, (bool enabled), (enabled))
IMPORT(font_info) void browser_font_info(const uint8_t *data, size_t count, const char *value, int64_t byte,
    int field, char *out, size_t size);

const char *hl_font_info(const uint8_t *data, size_t count, const char *value, int64_t byte, int field) {
    static thread_local char info[512] = {0};
    browser_font_info(data, count, value, byte, field, info, sizeof info);
    return info;
}

UI(Handle, canvas_new, (int w, int h, float x, float y), (w,h,x,y))
UI(bool, canvas_near, (Handle first, Handle second, int tolerance), (first,second,tolerance))
UI(void, canvas_drop, (Handle c), (c))
UI(int, canvas_extent, (Handle c, bool y), (c,y))
UI(int, canvas_rgb, (Handle c, int x, int y), (c,x,y))
UI(int, canvas_alpha, (Handle c, int x, int y), (c,x,y))
UI(void, canvas_translate, (Handle c, float x, float y), (c,x,y))
UI(void, canvas_clip, (Handle c, float x, float y, float w, float h), (c,x,y,w,h))
UI(void, canvas_scale, (Handle c, float factor), (c,factor))
UI(void, canvas_vertex, (Handle c, float x, float y, bool first), (c,x,y,first))
UI(void, canvas_polygon, (Handle c, float r, float g, float b, float a), (c,r,g,b,a))
UI(void, path_curve, (Handle c, float x1, float y1, float x2, float y2, float x, float y), (c,x1,y1,x2,y2,x,y))
UI(void, path_circle, (Handle c, float x, float y, float radius), (c,x,y,radius))
UI(void, path_close, (Handle c), (c))
UI(void, path_finish, (Handle c, float width, int cap, int join, bool even, float r, float g, float b, float a),
    (c,width,cap,join,even,r,g,b,a))
UI(Handle, ramp_new, (int64_t count), (count))
UI(void, ramp_stop, (Handle ramp, float at, float r, float g, float b, float a), (ramp,at,r,g,b,a))
UI(void, ramp_draw, (Handle c, Handle ramp, int kind, float x, float y, float u, float v, float grain,
    float width, int cap, int join, bool even), (c,ramp,kind,x,y,u,v,grain,width,cap,join,even))
UI(void, canvas_restore, (Handle c), (c))
UI(void, canvas_clear, (Handle c, float w, float h), (c,w,h))
UI(void, canvas_fill, (Handle c, float w, float h, float r, float g, float b, float a, bool precise), (c,w,h,r,g,b,a,precise))
UI(void, canvas_shape, (Handle c, float w, float h, float tl, float tr, float bl, float br, float border,
    float r, float g, float b, float a), (c,w,h,tl,tr,bl,br,border,r,g,b,a))
UI(void, canvas_gradient, (Handle c, float w, float h, float r, float g, float b, float a,
    float r2, float g2, float b2, float a2, float angle, bool radial, float x, float y, float stop),
    (c,w,h,r,g,b,a,r2,g2,b2,a2,angle,radial,x,y,stop))
UI(void, canvas_opacity, (Handle c, float alpha, bool group), (c,alpha,group))
UI(void, canvas_end_group, (Handle c), (c))
UI(void, canvas_shadow, (Handle c, float w, float h, float radius, float x, float y, float blur,
    float r, float g, float b, float a), (c,w,h,radius,x,y,blur,r,g,b,a))
UI(void, exclude_shadow, (Handle c, float x, float y, float w, float h, float radius, float blur, float a), (c,x,y,w,h,radius,blur,a))
UI(void, canvas_blur, (Handle c, float radius), (c,radius))
UI(void, canvas_blur_in_frame, (Handle c, float radius, float r, float g, float b), (c,radius,r,g,b))
UI(Handle, image_new, (const uint8_t *data, size_t count), (data,count))
UI(Handle, image_raw, (const uint8_t *data, size_t count, int w, int h), (data,count,w,h))
UI(void, image_retain, (Handle image), (image))
UI(void, image_drop, (Handle image), (image))
UI(int, image_dimension, (Handle image, bool y), (image,y))
UI(void, canvas_image, (Handle c, Handle image, float w, float h, bool fx, bool fy, bool nearest, int tint), (c,image,w,h,fx,fy,nearest,tint))
UI(void, canvas_cut, (Handle c, Handle image, float w, float h, bool vertical, float start, float end,
    bool fx, bool fy, bool nearest), (c,image,w,h,vertical,start,end,fx,fy,nearest))
UI(void, canvas_repeat, (Handle c, Handle image, float w, float h, float period), (c,image,w,h,period))
UI(Handle, picture_unpack, (const uint8_t *data, size_t count, bool qoi), (data,count,qoi))
UI(Handle, runs_new, (bool grid, bool boxes, float darkening, bool emoji), (grid,boxes,darkening,emoji))
UI(void, runs_drop, (Handle runs), (runs))
UI(void, runs_add, (Handle runs, int64_t start, int64_t end, const uint8_t *data, size_t count, float weight), (runs,start,end,data,count,weight))
UI(void, runs_room, (Handle runs, int64_t start, int64_t end, float width, float above, float below), (runs,start,end,width,above,below))
UI(void, runs_glyph, (Handle runs, int glyph), (runs,glyph))
UI(float, text_metric, (const char *text, const uint8_t *data, size_t count, float w, float size, float inset,
    float tracking, float pitch, bool wrap, bool words, float weight, int metric, Handle runs, int64_t byte),
    (text,data,count,w,size,inset,tracking,pitch,wrap,words,weight,metric,runs,byte))
UI(void, canvas_text, (Handle c, const char *text, float size, float w, float h, bool button), (c,text,size,w,h,button))
UI(void, canvas_type, (Handle c, const char *text, const uint8_t *data, size_t count, float w, float h, float size, float inset,
    float tracking, float pitch, int align, int color, bool top, bool wrap, bool words, float weight,
    int64_t start, int64_t end, Handle runs, int pass, float spread),
    (c,text,data,count,w,h,size,inset,tracking,pitch,align,color,top,wrap,words,weight,start,end,runs,pass,spread))

typedef struct Picture {
    size_t count;
    uint8_t bytes[];
} Picture;

IMPORT(pack) Handle browser_pack(Handle canvas, int format, size_t *size);
IMPORT(copy) void browser_copy(Handle data, uint8_t *bytes, size_t count);
IMPORT(pixels) void browser_pixels(Handle canvas, uint8_t *bytes, size_t count);

int hl_canvas_present(Handle canvas, HlSurface surface) {
    int w = hl_canvas_extent(canvas, false);
    int h = hl_canvas_extent(canvas, true);
    size_t size = (size_t)w * h * 4;
    uint8_t *pixels = malloc(size);
    if (pixels) browser_pixels(canvas, pixels, size);
    int status = hl_gpu_present_bgra(surface, pixels, size, w, h);
    free(pixels);
    return status;
}

static Picture *encode(Handle canvas, int format) {
    size_t size = 0;
    Handle data = browser_pack(canvas, format, &size);
    if (!data) return NULL;
    Picture *picture = malloc(sizeof(Picture) + size);
    if (picture) picture->count = size;
    browser_copy(data, picture ? picture->bytes : NULL, size);
    return picture;
}

Picture *hl_picture_pack(Handle canvas, bool qoi) { return encode(canvas, qoi ? 1 : 0); }
Picture *hl_canvas_jpeg(Handle canvas) { return encode(canvas, 2); }
Picture *hl_canvas_encode(Handle canvas) { return encode(canvas, 3); }

typedef struct Rectangle {
    float x, y, w, h, r, g, b;
} Rectangle;

typedef struct Batch {
    size_t count;
    Rectangle rects[];
} Batch;

int hl_batch_capacity(void) { return 16384 / sizeof(Rectangle); }
bool hl_batch_supports(int samples) { return samples == 1; }

Batch *hl_batch_new(int64_t count) {
    if (count < 0 || count > (SIZE_MAX - sizeof(Batch)) / sizeof(Rectangle)) return NULL;
    Batch *batch = calloc(1, sizeof(Batch) + count * sizeof(Rectangle));
    if (batch) batch->count = count;
    return batch;
}

void hl_batch_rect(Batch *batch, int64_t index, float x, float y, float w, float h, float r, float g, float b) {
    if ((uint64_t)index < batch->count) batch->rects[index] = (Rectangle){x, y, w, h, r, g, b};
}

IMPORT(batch) void browser_batch(Handle canvas, Rectangle *rects, size_t count, bool triangle,
    float ax, float ay, float bx, float by, float cx, float cy, float r, float g, float b);

bool hl_batch_finish(Batch *batch, Handle canvas, int samples, bool triangle, float ax, float ay, float bx, float by,
                     float cx, float cy, float r, float g, float b) {
    bool ok = hl_batch_supports(samples);
    if (ok) browser_batch(canvas, batch->rects, batch->count, triangle, ax, ay, bx, by, cx, cy, r, g, b);
    free(batch);
    return ok;
}
int64_t hl_png_size(Picture *picture) { return picture->count; }
uint8_t hl_png_byte(Picture *picture, int64_t i) { return (uint64_t)i < picture->count ? picture->bytes[i] : 0; }
void hl_png_drop(Picture *picture) { free(picture); }

int32_t hl_color_difference(int32_t a, int32_t b) {
    return abs((a >> 16) - (b >> 16)) + abs(((a >> 8) & 255) - ((b >> 8) & 255)) + abs((a & 255) - (b & 255));
}

int64_t hl_render_frame(bool advance) {
    static int64_t frame = 0;
    return advance ? __atomic_add_fetch(&frame, 1, __ATOMIC_RELAXED) : __atomic_load_n(&frame, __ATOMIC_RELAXED);
}

double hl_monotonic(void) {
    return hilen_clock();
}

bool hl_canvas_png(Handle c, const char *path, int x, int y) { return false; }
bool hl_defer_failure(void) { return false; }
bool hl_preview_probe(int x, int y, int color) { return false; }
bool hl_preview(Handle c, const char *test, int w, int h, float x, float y, bool pause) { return false; }
const char *hl_preview_error(void) { return "interactive test previews are unavailable in a browser"; }
