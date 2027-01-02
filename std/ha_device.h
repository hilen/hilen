#pragma once
#include "abi.h"
#include <stdbool.h>
#include <stdint.h>

struct HaDevices;
typedef void (HILEN_CALL *AudioTransfer)(void *, void *, uint32_t);
HILEN_CALL struct HaDevices* ha_devices(bool input);
HILEN_CALL void ha_devices_free(struct HaDevices *devices);
HILEN_CALL int64_t ha_count(struct HaDevices *devices);
HILEN_CALL const char* ha_name(struct HaDevices *devices, int64_t index);
HILEN_CALL void* hl_audio_open(const char *name, int32_t rate, int32_t channels, bool input, void *owner, AudioTransfer transfer);
HILEN_CALL bool hl_audio_stop(void *device);
HILEN_CALL void hl_audio_close(void *device);
