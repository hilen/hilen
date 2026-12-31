#include <jni.h>
#include <limits.h>

static JavaVM *clip_vm;
static jclass clip_class;

void hl_clip_init(JNIEnv *env, jclass type) {
    if ((*env)->GetJavaVM(env, &clip_vm) == JNI_OK)
        clip_class = (*env)->NewGlobalRef(env, type);
}

static bool clip_exchange(int kind, ClipboardData *out, const uint8_t *bytes, size_t size) {
    if (!clip_class || size > INT_MAX) return false;
    JNIEnv *env = NULL;
    bool detach = (*clip_vm)->GetEnv(clip_vm, (void **)&env, JNI_VERSION_1_6) == JNI_EDETACHED;
    if (detach && (*clip_vm)->AttachCurrentThread(clip_vm, &env, NULL) != JNI_OK) return false;
    if (!env) return false;
    bool ok = false;
    jmethodID method = (*env)->GetStaticMethodID(env, clip_class, "clipboard", "(I[B)[B");
    jbyteArray input = NULL, result = NULL;
    if (!method) goto done;
    if (!out) {
        input = (*env)->NewByteArray(env, (jsize)size);
        if (!input) goto done;
        (*env)->SetByteArrayRegion(env, input, 0, (jsize)size, (const jbyte *)bytes);
        if ((*env)->ExceptionCheck(env)) goto done;
    }
    result = (*env)->CallStaticObjectMethod(env, clip_class, method, kind, input);
    if ((*env)->ExceptionCheck(env) || !result) goto done;
    if (out) {
        jsize count = (*env)->GetArrayLength(env, result);
        jbyte *data = (*env)->GetByteArrayElements(env, result, NULL);
        if (!data) goto done;
        ok = clip_append(out, data, count);
        (*env)->ReleaseByteArrayElements(env, result, data, JNI_ABORT);
    } else ok = true;
done:
    if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
    if (input) (*env)->DeleteLocalRef(env, input);
    if (result) (*env)->DeleteLocalRef(env, result);
    if (detach) (*clip_vm)->DetachCurrentThread(clip_vm);
    return ok;
}

static bool clip_load(int kind, ClipboardData *data) {
    return clip_exchange(kind, data, NULL, 0);
}

static bool clip_store(int kind, const uint8_t *bytes, size_t size) {
    return clip_exchange(kind, NULL, bytes, size);
}
