#include <jni.h>
#include <limits.h>
#include "entry.h"
#include "std/clipboard.h"
#include "std/hilen_net.h"

static JavaVM *vm;
static jclass activity;
#include "android_window.h"

static bool verify_chain(JNIEnv *env, const char *host, void *chain, HilenCertificateReader next) {
    const uint8_t *bytes;
    size_t length;
    jsize count = 0;
    void *cursor = chain;
    while (next(&cursor, &bytes, &length)) {
        if (!bytes || !length || length > INT_MAX || count == INT_MAX) return false;
        count++;
    }
    if (!count) return false;
    jmethodID verify = (*env)->GetStaticMethodID(env, activity, "verifyServer", "(Ljava/lang/String;[[B)Z");
    if (!verify) return false;
    jstring name = (*env)->NewStringUTF(env, host);
    if (!name) return false;
    jclass array = (*env)->FindClass(env, "[B");
    if (!array) return false;
    jobjectArray certs = (*env)->NewObjectArray(env, count, array, NULL);
    if (!certs) return false;
    for (jsize i = 0; i < count; i++) {
        if (!next(&chain, &bytes, &length)) return false;
        jbyteArray der = (*env)->NewByteArray(env, (jsize)length);
        if (!der) return false;
        (*env)->SetByteArrayRegion(env, der, 0, (jsize)length, (const jbyte *)bytes);
        if ((*env)->ExceptionCheck(env)) return false;
        (*env)->SetObjectArrayElement(env, certs, i, der);
        (*env)->DeleteLocalRef(env, der);
        if ((*env)->ExceptionCheck(env)) return false;
    }
    return (*env)->CallStaticBooleanMethod(env, activity, verify, name, certs) == JNI_TRUE;
}

bool hl_android_verify_server(const char *host, void *chain, HilenCertificateReader next) {
    if (!vm || !activity || !host || !*host || !chain || !next) return false;
    JNIEnv *env = NULL;
    jint status = (*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6);
    bool attach = status == JNI_EDETACHED;
    if (attach) status = (*vm)->AttachCurrentThread(vm, &env, NULL);
    if (status != JNI_OK) return false;
    bool valid = false;
    if ((*env)->PushLocalFrame(env, 8) == JNI_OK) {
        valid = verify_chain(env, host, chain, next);
        (*env)->PopLocalFrame(env, NULL);
    }
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
        valid = false;
    }
    if (attach) (*vm)->DetachCurrentThread(vm);
    return valid;
}

JNIEXPORT jint JNICALL Java_org_hilen_mobile_Main_execute(JNIEnv* env, jclass type, jstring folder,
                                                         jint workers, jboolean diagnostics) {
    if ((*env)->GetJavaVM(env, &vm) != JNI_OK) return -1;
    activity = (*env)->NewGlobalRef(env, type);
    if (!activity) return -1;
    hl_clip_init(env, type);
    jclass window = (*env)->FindClass(env, "org/hilen/mobile/NativeWindow");
    if (!window) return -1;
    window_type = (*env)->NewGlobalRef(env, window);
    if (!window_type) return -1;
    const char* path = (*env)->GetStringUTFChars(env, folder, NULL);
    if (!path) return -1;
    int result = hilen_mobile_run(path, workers, diagnostics);
    (*env)->ReleaseStringUTFChars(env, folder, path);
    return result;
}
