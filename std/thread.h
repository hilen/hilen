#ifndef HILEN_THREAD_H
#define HILEN_THREAD_H

#include <stddef.h>

#include "array.h"

typedef void (*hilen_worker)(void *input, void *work, void *result);

void hilen_shared_clone(int64_t id);
void hilen_shared_drop(int64_t id);
int64_t hilen_spawn(const hilen_type *input_type, const void *input, const hilen_type *work_type,
                   const void *work, const hilen_type *result_type, hilen_worker run);
void hilen_join(int64_t id, void *result);
bool hilen_finished(int64_t id);
int64_t hilen_mutex(const hilen_type *type, const void *value);
void hilen_mutex_load(int64_t id, void *result);
void *hilen_lock(int64_t id);
void hilen_unlock(int64_t id);
int64_t hilen_guard(int64_t id, int32_t wait, int32_t interruptible);
void hilen_guard_drop(int64_t id);
void *hilen_guard_value(int64_t id);
void hilen_guard_load(int64_t id, void *result);
void hilen_guard_store(int64_t id, const void *value);
int64_t hilen_channel(const hilen_type *type);
bool hilen_send(int64_t id, const void *value);
bool hilen_receive(int64_t id, void *result, int32_t wait);
void hilen_close(int64_t id);
float hilen_atomic_add_f32(_Atomic float *cell, float amount);
double hilen_atomic_add_f64(_Atomic double *cell, double amount);
void *hilen_atomic_alloc(size_t bytes);
void hilen_atomic_clone(void *value);
void hilen_atomic_drop(void *value);

typedef enum hilen_task_mode : uint8_t {
    HILEN_LAZY,
    HILEN_SCOPED,
    HILEN_DETACHED
} hilen_task_mode;

typedef void (*hilen_task_fn)(void *work, void *output);

int64_t hilen_task_new(int32_t mode, const hilen_type *type, const void *work,
                       const hilen_type *output, hilen_task_fn run);
void hilen_task_clone(int64_t id);
void hilen_task_drop(int64_t id);
void hilen_task_cancel(int64_t id);
bool hilen_task_wait_for(int64_t id, double seconds);
typedef void *HilenGate;
typedef void *HilenSlot;
HilenGate hl_semaphore(int64_t count);
HilenSlot hl_permit(HilenGate gate, int32_t wait);
void hl_gate_clone(HilenGate gate);
void hl_gate_drop(HilenGate gate);
void hl_slot_clone(HilenSlot slot);
void hl_slot_drop(HilenSlot slot);
bool hilen_task_finished(int64_t id);
void hilen_task_wait(int64_t id, void *output, int32_t interruptible);
bool hilen_task_cancelled();
bool hilen_task_pause(double seconds, int32_t interruptible);
bool hilen_task_running();
void hilen_task_park(const _Atomic uint64_t *signal, uint64_t observed, int32_t interruptible);
void hilen_task_notify();
void hilen_task_park_until(const _Atomic uint64_t *signal, double deadline);

#endif
