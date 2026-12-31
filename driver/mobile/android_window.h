#ifndef HILEN_ANDROID_WINDOW_H
#define HILEN_ANDROID_WINDOW_H
#include "std/window.h"
#include <android/native_window_jni.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <string.h>
#include <stdlib.h>

typedef struct AndroidInput {
    struct AndroidInput *next;
    int kind;
    int64_t id;
    float x, y, pressure;
    char text[];
} AndroidInput;

typedef struct AndroidWindow {
    jobject dialog;
    atomic_int refs;
    pthread_mutex_t lock;
    int width, height, insets[4];
    float scale;
    bool resized, suspended;
    AndroidInput *head, *tail, *current;
} AndroidWindow;

static jclass window_type;
static thread_local const char *window_error = "";

static JNIEnv *window_env(bool *detach) {
    JNIEnv *env = NULL;
    *detach = (*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6) == JNI_EDETACHED;
    if (*detach && (*vm)->AttachCurrentThread(vm, &env, NULL) != JNI_OK) return NULL;
    return env;
}

JNIEXPORT void JNICALL Java_org_hilen_mobile_NativeWindow_metrics(JNIEnv *env, jclass type,
        jlong pointer, jint width, jint height, jfloat scale, jint left, jint top, jint right, jint bottom) {
    AndroidWindow *state = (AndroidWindow *)pointer;
    pthread_mutex_lock(&state->lock);
    state->resized = state->resized || state->width != width || state->height != height || state->scale != scale;
    state->width = width;
    state->height = height;
    state->scale = scale;
    int insets[] = {left, top, right, bottom};
    for (int i = 0; i < 4; i++) state->insets[i] = lroundf(insets[i] / scale);
    pthread_mutex_unlock(&state->lock);
}

JNIEXPORT void JNICALL Java_org_hilen_mobile_NativeWindow_event(JNIEnv *env, jclass type,
        jlong pointer, jint kind, jlong id, jfloat x, jfloat y, jfloat pressure, jbyteArray text) {
    AndroidWindow *state = (AndroidWindow *)pointer;
    int count = text ? (*env)->GetArrayLength(env, text) : 0;
    AndroidInput *event = calloc(1, sizeof(*event) + count + 1);
    if (!event) return;
    event->kind = kind;
    event->id = id;
    event->x = x;
    event->y = y;
    event->pressure = pressure;
    if (count) (*env)->GetByteArrayRegion(env, text, 0, count, (jbyte *)event->text);
    pthread_mutex_lock(&state->lock);
    if (kind == 13 || kind == 14) state->suspended = kind == 13;
    if (state->tail) state->tail->next = event;
    else state->head = event;
    state->tail = event;
    pthread_mutex_unlock(&state->lock);
}

HlWindow hl_window_open(const char *title, int32_t w, int32_t h, bool visible) {
    window_error = "window dimensions must be positive";
    if (w <= 0 || h <= 0) return NULL;
    window_error = "cannot create Android window";
    bool detach;
    JNIEnv *env = window_env(&detach);
    if (!env) return NULL;
    AndroidWindow *state = calloc(1, sizeof(*state));
    if (state) {
        pthread_mutex_init(&state->lock, NULL);
        state->refs = 1;
        size_t length = strlen(title);
        jmethodID open = (*env)->GetStaticMethodID(env, window_type, "open", "(J[BZ)Lorg/hilen/mobile/NativeWindow;");
        jbyteArray name = open ? (*env)->NewByteArray(env, length) : NULL;
        if (name) {
            (*env)->SetByteArrayRegion(env, name, 0, length, (const jbyte *)title);
            jobject dialog = (*env)->CallStaticObjectMethod(env, window_type, open, (jlong)state, name, visible);
            if (dialog) {
                state->dialog = (*env)->NewGlobalRef(env, dialog);
                (*env)->DeleteLocalRef(env, dialog);
            }
            (*env)->DeleteLocalRef(env, name);
        }
        if (!state->dialog) {
            pthread_mutex_destroy(&state->lock);
            free(state);
            state = NULL;
        }
    }
    if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
    if (detach) (*vm)->DetachCurrentThread(vm);
    return state;
}

HlWindow hl_window_cover(const char *title, int32_t x, int32_t y, int32_t w, int32_t h) {
    window_error = "Android does not support desktop cover windows";
    return NULL;
}

static bool window_command(AndroidWindow *state, int op, int x, int y, int w, int h) {
    bool detach;
    JNIEnv *env = window_env(&detach);
    if (!env) return false;
    jmethodID command = (*env)->GetMethodID(env, window_type, "command", "(IIIII)Z");
    bool ok = command && (*env)->CallBooleanMethod(env, state->dialog, command, op, x, y, w, h);
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
        ok = false;
    }
    if (!op && ok) (*env)->DeleteGlobalRef(env, state->dialog);
    if (detach) (*vm)->DetachCurrentThread(vm);
    if (!ok) window_error = "Android window command failed";
    return ok;
}

void hl_window_retain(HlWindow handle) { atomic_fetch_add(&((AndroidWindow *)handle)->refs, 1); }

void hl_window_drop(HlWindow handle) {
    AndroidWindow *state = handle;
    if (atomic_fetch_sub(&state->refs, 1) != 1) return;
    if (!window_command(state, 0, 0, 0, 0, 0)) return;
    while (state->head) {
        AndroidInput *event = state->head;
        state->head = event->next;
        free(event);
    }
    free(state->current);
    pthread_mutex_destroy(&state->lock);
    free(state);
}

int32_t hl_window_poll(HlWindow handle) {
    AndroidWindow *state = handle;
    pthread_mutex_lock(&state->lock);
    free(state->current);
    state->current = state->head;
    int kind = 0;
    if (state->current) {
        state->head = state->current->next;
        if (!state->head) state->tail = NULL;
        kind = state->current->kind;
    } else if (state->resized) {
        state->resized = false;
        kind = 2;
    }
    pthread_mutex_unlock(&state->lock);
    return kind;
}

#ifdef HILEN_ANDROID_GPU
ANativeWindow *hl_window_android(HlWindow handle) {
    AndroidWindow *state = handle;
    bool detach;
    JNIEnv *env = window_env(&detach);
    if (!env) return NULL;
    jmethodID method = (*env)->GetMethodID(env, window_type, "surface", "()Landroid/view/Surface;");
    jobject surface = method ? (*env)->CallObjectMethod(env, state->dialog, method) : NULL;
    if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
    ANativeWindow *window = surface ? ANativeWindow_fromSurface(env, surface) : NULL;
    if (surface) (*env)->DeleteLocalRef(env, surface);
    if (detach) (*vm)->DetachCurrentThread(vm);
    return window;
}

bool hl_window_pixels(HlWindow handle, int *width, int *height) {
    AndroidWindow *state = handle;
    pthread_mutex_lock(&state->lock);
    *width = state->width;
    *height = state->height;
    pthread_mutex_unlock(&state->lock);
    return true;
}

#endif

int32_t hl_window_dimension(HlWindow handle, int32_t axis) {
    AndroidWindow *state = handle;
    pthread_mutex_lock(&state->lock);
    int size = axis % 2 ? state->height : state->width;
    if (axis < 2) size = lroundf(size / state->scale);
    pthread_mutex_unlock(&state->lock);
    return size;
}

double hl_window_scale(HlWindow handle) {
    AndroidWindow *state = handle;
    pthread_mutex_lock(&state->lock);
    double scale = state->scale;
    pthread_mutex_unlock(&state->lock);
    return scale;
}

int32_t hl_window_safe_inset(HlWindow handle, int32_t edge) {
    AndroidWindow *state = handle;
    pthread_mutex_lock(&state->lock);
    int inset = edge >= 0 && edge < 4 ? state->insets[edge] : 0;
    pthread_mutex_unlock(&state->lock);
    return inset;
}

bool hl_window_suspended(HlWindow handle) {
    AndroidWindow *state = handle;
    pthread_mutex_lock(&state->lock);
    bool value = state->suspended;
    pthread_mutex_unlock(&state->lock);
    return value;
}

bool hl_window_resize(HlWindow handle, int32_t w, int32_t h) {
    window_error = "Android controls window dimensions";
    return false;
}

bool hl_window_text_input(HlWindow handle, bool enabled) {
    return window_command(handle, enabled ? 1 : 2, 0, 0, 0, 0);
}

bool hl_window_text_input_area(HlWindow handle, int32_t x, int32_t y, int32_t w, int32_t h, int32_t cursor) {
    return window_command(handle, 3, x, y, w, h);
}

const char *hl_window_error(void) { return window_error; }
const char *hl_window_key(HlWindow handle) {
    AndroidInput *event = ((AndroidWindow *)handle)->current;
    return event && (event->kind == 5 || event->kind == 6) ? event->text : "";
}
const char *hl_window_text(HlWindow handle) {
    AndroidInput *event = ((AndroidWindow *)handle)->current;
    return event && event->kind == 7 ? event->text : "";
}
bool hl_window_control_released(HlWindow handle) {
    AndroidInput *event = ((AndroidWindow *)handle)->current;
    return event && event->kind == 6 && !strncmp(event->text, "CTRL_", 5);
}
int32_t hl_window_edit_start(HlWindow handle) { return -1; }
int32_t hl_window_edit_length(HlWindow handle) { return -1; }
int64_t hl_window_touch_id(HlWindow handle) {
    AndroidInput *event = ((AndroidWindow *)handle)->current;
    return event ? event->id : 0;
}
double hl_window_touch(HlWindow handle, int32_t axis) {
    AndroidInput *event = ((AndroidWindow *)handle)->current;
    return !event ? 0 : axis == 0 ? event->x : axis == 1 ? event->y : event->pressure;
}
double hl_window_pointer(HlWindow handle, int32_t axis) { return hl_window_touch(handle, axis); }
#endif
