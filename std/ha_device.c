#include "ha_device.h"
#include <stdlib.h>
#include <string.h>

#if defined(__ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__)
#include <AudioToolbox/AudioToolbox.h>
#include <CoreAudio/CoreAudio.h>
#include <stdatomic.h>

__asm__(".linker_option \"-framework\", \"AudioToolbox\"");
__asm__(".linker_option \"-framework\", \"CoreAudio\"");
__asm__(".linker_option \"-framework\", \"CoreFoundation\"");

typedef struct HaDevice {
    AudioObjectID id;
    char name[1024];
} HaDevice;

typedef struct HaDevices {
    size_t count;
    HaDevice items[];
} HaDevices;

typedef struct HaQueue {
    AudioQueueRef queue;
    AudioTransfer transfer;
    void *owner;
    uint32_t stride;
    atomic_bool stopped;
} HaQueue;

HILEN_CALL HaDevices* ha_devices(bool input) {
    AudioObjectPropertyAddress addr = {kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal, 0};
    UInt32 size = 0;
    if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &addr, 0, NULL, &size)) return NULL;
    AudioObjectID *ids = malloc(size);
    if (!ids || AudioObjectGetPropertyData(kAudioObjectSystemObject, &addr, 0, NULL, &size, ids)) {
        free(ids);
        return NULL;
    }
    size_t count = size / sizeof(*ids);
    HaDevices *list = calloc(1, sizeof(*list) + count * sizeof(HaDevice));
    for (size_t i = 0; list && i < count; ++i) {
        addr.mSelector = kAudioDevicePropertyStreams;
        addr.mScope = input ? kAudioDevicePropertyScopeInput : kAudioDevicePropertyScopeOutput;
        if (AudioObjectGetPropertyDataSize(ids[i], &addr, 0, NULL, &size) || !size) continue;
        addr.mSelector = kAudioObjectPropertyName;
        addr.mScope = kAudioObjectPropertyScopeGlobal;
        CFStringRef label = NULL;
        size = sizeof(label);
        if (AudioObjectGetPropertyData(ids[i], &addr, 0, NULL, &size, &label) || !label) continue;
        HaDevice *item = &list->items[list->count];
        if (CFStringGetCString(label, item->name, sizeof(item->name), kCFStringEncodingUTF8)) {
            item->id = ids[i];
            ++list->count;
        }
        CFRelease(label);
    }
    free(ids);
    return list;
}

HILEN_CALL void ha_devices_free(HaDevices *list) { free(list); }
HILEN_CALL int64_t ha_count(HaDevices *list) { return list->count; }
HILEN_CALL const char* ha_name(HaDevices *list, int64_t i) {
    return i >= 0 && (size_t)i < list->count ? list->items[i].name : "";
}

static bool select_device(AudioQueueRef queue, const char *name, bool input) {
    HaDevices *list = ha_devices(input);
    if (!list) return false;
    bool ok = false;
    for (size_t i = 0; i < list->count; ++i) {
        if (strcmp(list->items[i].name, name)) continue;
        AudioObjectPropertyAddress addr = {kAudioDevicePropertyDeviceUID, kAudioObjectPropertyScopeGlobal, 0};
        CFStringRef uid = NULL;
        UInt32 size = sizeof(uid);
        if (!AudioObjectGetPropertyData(list->items[i].id, &addr, 0, NULL, &size, &uid) && uid) {
            ok = !AudioQueueSetProperty(queue, kAudioQueueProperty_CurrentDevice, &uid, sizeof(uid));
            CFRelease(uid);
        }
        break;
    }
    free(list);
    return ok;
}

static void output_buffer(void *context, AudioQueueRef queue, AudioQueueBufferRef buffer) {
    HaQueue *device = context;
    if (atomic_load(&device->stopped)) return;
    buffer->mAudioDataByteSize = buffer->mAudioDataBytesCapacity;
    device->transfer(device->owner, buffer->mAudioData, buffer->mAudioDataByteSize / device->stride);
    AudioQueueEnqueueBuffer(queue, buffer, 0, NULL);
}

static void input_buffer(void *context, AudioQueueRef queue, AudioQueueBufferRef buffer,
                         const AudioTimeStamp *time, UInt32 packets, const AudioStreamPacketDescription *info) {
    HaQueue *device = context;
    if (atomic_load(&device->stopped)) return;
    device->transfer(device->owner, buffer->mAudioData, buffer->mAudioDataByteSize / device->stride);
    AudioQueueEnqueueBuffer(queue, buffer, 0, NULL);
}

HILEN_CALL bool hl_audio_stop(void *handle) {
    HaQueue *device = handle;
    if (atomic_exchange(&device->stopped, true)) return true;
    return !AudioQueueStop(device->queue, true);
}

HILEN_CALL void hl_audio_close(void *handle) {
    HaQueue *device = handle;
    hl_audio_stop(device);
    AudioQueueDispose(device->queue, true);
    free(device);
}

HILEN_CALL void* hl_audio_open(const char *name, int32_t rate, int32_t channels, bool input,
                               void *owner, AudioTransfer transfer) {
    if (channels < 1 || channels > 2 || rate < 8000 || rate > 192000) return NULL;
    HaQueue *device = calloc(1, sizeof(*device));
    if (!device) return NULL;
    device->transfer = transfer;
    device->owner = owner;
    device->stride = channels * (input ? 2 : 4);
    AudioStreamBasicDescription fmt = {
        .mSampleRate = rate, .mFormatID = kAudioFormatLinearPCM,
        .mFormatFlags = kAudioFormatFlagIsPacked | (input ? kAudioFormatFlagIsSignedInteger : kAudioFormatFlagIsFloat),
        .mBytesPerPacket = device->stride, .mFramesPerPacket = 1, .mBytesPerFrame = device->stride,
        .mChannelsPerFrame = channels, .mBitsPerChannel = input ? 16 : 32
    };
    OSStatus status = input ? AudioQueueNewInput(&fmt, input_buffer, device, NULL, NULL, 0, &device->queue)
                            : AudioQueueNewOutput(&fmt, output_buffer, device, NULL, NULL, 0, &device->queue);
    if (status) {
        free(device);
        return NULL;
    }
    if (*name && !select_device(device->queue, name, input)) goto fail;
    for (int i = 0; i < 3; ++i) {
        AudioQueueBufferRef buffer;
        UInt32 size = device->stride * (rate / 100);
        if (AudioQueueAllocateBuffer(device->queue, size, &buffer)) goto fail;
        if (!input) {
            memset(buffer->mAudioData, 0, size);
            buffer->mAudioDataByteSize = size;
        }
        if (AudioQueueEnqueueBuffer(device->queue, buffer, 0, NULL)) goto fail;
    }
    if (!AudioQueueStart(device->queue, NULL)) return device;
fail:
    hl_audio_close(device);
    return NULL;
}
#endif
