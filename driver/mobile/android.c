#include <jni.h>
#include "entry.h"

JNIEXPORT jint JNICALL Java_org_hilen_mobile_Main_execute(JNIEnv *env, jclass type, jstring folder,
                                                         jint workers, jboolean diagnostics) {
    const char *path = (*env)->GetStringUTFChars(env, folder, NULL);
    if (!path) return -1;
    int result = hilen_mobile_run(path, workers, diagnostics);
    (*env)->ReleaseStringUTFChars(env, folder, path);
    return result;
}
