#include "hilen_desktop.h"
#include <stdlib.h>
#include <string.h>

typedef struct StoredValue {
    unsigned char *data;
    size_t size;
    bool found;
} StoredValue;

static StoredValue *stored_new(size_t size) {
    StoredValue *v = calloc(1, sizeof(*v));
    if (!v) return NULL;
    v->data = malloc(size ? size : 1);
    if (!v->data) {
        free(v);
        return NULL;
    }
    v->size = size;
    v->found = true;
    return v;
}

static StoredValue *stored_copy(const void *src, size_t size) {
    StoredValue *v = stored_new(size);
    if (v) {
        v->found = src != NULL;
        if (size) memcpy(v->data, src, size);
    }
    return v;
}

HILEN_CALL void stored_free(StoredValue *value) {
    volatile uint8_t *bytes = value->data;
    for (size_t i = 0; i < value->size; ++i) bytes[i] = 0;
    free(value->data);
    free(value);
}

HILEN_CALL const unsigned char* stored_bytes(StoredValue *value, size_t *count) {
    *count = value->size;
    return value->data;
}

HILEN_CALL bool stored_found(StoredValue *value) { return value->found; }

#if defined(__ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__)
#include <unistd.h>
#include <stdio.h>
#include <uuid/uuid.h>
#include <time.h>

HILEN_CALL bool hl_private_write(const char *path, const uint8_t *bytes, size_t size) {
    char temp[4096];
    int length = snprintf(temp, sizeof temp, "%s.XXXXXX", path);
    if (length < 0 || (size_t)length >= sizeof temp) return false;
    int fd = mkstemp(temp);
    if (fd < 0) return false;
    FILE *stream = fdopen(fd, "wb");
    bool ok = false;
    if (stream) {
        ok = fwrite(bytes, 1, size, stream) == size;
        if (fclose(stream)) ok = false;
    } else {
        close(fd);
    }
    if (ok && !rename(temp, path)) return true;
    unlink(temp);
    return false;
}

HILEN_CALL const char* hl_legacy_device_id(void) {
    static _Thread_local uuid_string_t result;
    uuid_t id;
    const struct timespec timeout = {.tv_sec = 1};
    if (gethostuuid(id, &timeout)) return NULL;
    uuid_unparse_upper(id, result);
    return result;
}

#include <Security/Security.h>
#include <CoreFoundation/CoreFoundation.h>
__asm__(".linker_option \"-framework\", \"Security\"");
__asm__(".linker_option \"-framework\", \"CoreFoundation\"");

HILEN_CALL StoredValue* system_secret(const char *slot, int32_t op, const char *value) {
    CFStringRef name = CFStringCreateWithCString(NULL, slot, kCFStringEncodingUTF8);
    if (!name) return NULL;
    CFMutableDictionaryRef query = CFDictionaryCreateMutable(NULL, 0,
        &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    CFDictionarySetValue(query, kSecClass, kSecClassGenericPassword);
    CFDictionarySetValue(query, kSecAttrService, name);
    CFDictionarySetValue(query, kSecAttrAccount, CFSTR("dev.hilen.Secret"));
    CFRelease(name);
    StoredValue *result = NULL;
    if (op == 0) {
        CFDictionarySetValue(query, kSecReturnData, kCFBooleanTrue);
        CFTypeRef data = NULL;
        OSStatus status = SecItemCopyMatching(query, &data);
        if (status == errSecItemNotFound) result = stored_copy(NULL, 0);
        if (status == errSecSuccess) {
            result = stored_copy(CFDataGetBytePtr(data), CFDataGetLength(data));
            if (result) result->found = true;
            CFRelease(data);
        }
    } else if (op == 1) {
        CFDataRef data = CFDataCreate(NULL, (const UInt8 *)value, strlen(value));
        CFMutableDictionaryRef update = CFDictionaryCreateMutable(NULL, 0,
            &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        CFDictionarySetValue(update, kSecValueData, data);
        OSStatus status = SecItemUpdate(query, update);
        if (status == errSecItemNotFound) {
            CFDictionarySetValue(query, kSecValueData, data);
            CFDictionarySetValue(query, kSecAttrAccessible, kSecAttrAccessibleWhenUnlockedThisDeviceOnly);
            status = SecItemAdd(query, NULL);
        }
        if (status == errSecSuccess) result = stored_new(0);
        CFRelease(data);
        CFRelease(update);
    } else {
        OSStatus status = SecItemDelete(query);
        if (status == errSecSuccess || status == errSecItemNotFound) result = stored_new(0);
    }
    CFRelease(query);
    return result;
}
#else
HILEN_CALL bool hl_private_write(const char *path, const uint8_t *bytes, size_t size) { return false; }
HILEN_CALL const char* hl_legacy_device_id(void) { return NULL; }
HILEN_CALL StoredValue* system_secret(const char *slot, int32_t op, const char *value) { return NULL; }
#endif
