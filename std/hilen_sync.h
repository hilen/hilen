#ifndef HILEN_SYNC_H
#define HILEN_SYNC_H

#include "abi.h"
#include <stdint.h>
#include <stddef.h>

typedef void* HilenMonitor;
typedef void (HILEN_CALL* HilenThreadFn)(void*);
HILEN_CALL void* hilen_thread_slot(const void *key, size_t size, HilenThreadFn destroy);

HILEN_CALL HilenMonitor hilen_monitor_new(void);
HILEN_CALL void hilen_monitor_drop(HilenMonitor monitor);
HILEN_CALL void hilen_monitor_lock(HilenMonitor monitor);
HILEN_CALL void hilen_monitor_unlock(HilenMonitor monitor);
HILEN_CALL int64_t hilen_monitor_deadline(int32_t milliseconds);
HILEN_CALL bool hilen_monitor_wait(HilenMonitor monitor, int64_t deadline);
HILEN_CALL void hilen_monitor_signal(HilenMonitor monitor);
HILEN_CALL bool hilen_run_blocking(HilenThreadFn run, HilenThreadFn interrupt, void* input);
HILEN_CALL void hilen_set_thread_error(const char* reason);
HILEN_CALL const char* hilen_thread_error(void);

#endif
