#ifndef HILEN_THREAD_H
#define HILEN_THREAD_H

#include "abi.h"
#include <stddef.h>

#include "array.h"

typedef void (HILEN_CALL *hilen_worker)(void *input, void *work, void *result);

HILEN_CALL void hilen_shared_clone(int64_t id);
HILEN_CALL void hilen_shared_drop(int64_t id);
HILEN_CALL int64_t hilen_spawn(const hilen_type *input_type, const void *input, const hilen_type *work_type,
                   const void *work, const hilen_type *result_type, hilen_worker run);
HILEN_CALL void hilen_join(int64_t id, void *result);
HILEN_CALL bool hilen_finished(int64_t id);
HILEN_CALL int64_t hilen_mutex(const hilen_type *type, const void *value);
HILEN_CALL void hilen_mutex_load(int64_t id, void *result);
HILEN_CALL void *hilen_lock(int64_t id);
HILEN_CALL void hilen_unlock(int64_t id);
HILEN_CALL int64_t hilen_guard(int64_t id, int32_t wait, int32_t interruptible);
HILEN_CALL void hilen_guard_drop(int64_t id);
HILEN_CALL void *hilen_guard_value(int64_t id);
HILEN_CALL void hilen_guard_load(int64_t id, void *result);
HILEN_CALL void hilen_guard_store(int64_t id, const void *value);
HILEN_CALL int64_t hilen_channel(const hilen_type *type);
HILEN_CALL bool hilen_send(int64_t id, const void *value);
HILEN_CALL int64_t hilen_broadcast(const hilen_type *type);
HILEN_CALL int64_t hilen_subscribe(int64_t id);
HILEN_CALL bool hilen_broadcast_send(int64_t id, const void *value);
HILEN_CALL void hilen_broadcast_close(int64_t id);
typedef enum HChoiceKind : uint8_t {
    H_RECEIVE,
    H_SEND,
    H_TIMER,
    H_WAIT
} HChoiceKind;

typedef struct HChoice {
    HChoiceKind kind;
    int64_t id;
    void *output;
    const void *input;
    double seconds;
    struct Fiber *fiber;
} HChoice;

HILEN_CALL bool hilen_select_receive(int64_t id, void *output, bool *received);
HILEN_CALL void hilen_notify_selectors(void);
HILEN_CALL int64_t hilen_select(HChoice *choices, int64_t count, _Atomic uint64_t *turn, bool *received);
HILEN_CALL bool hilen_receive(int64_t id, void *result, int32_t wait);
HILEN_CALL void hilen_close(int64_t id);
HILEN_CALL float hilen_atomic_add_f32(_Atomic float *cell, float amount);
HILEN_CALL double hilen_atomic_add_f64(_Atomic double *cell, double amount);
HILEN_CALL void *hilen_atomic_alloc(size_t bytes);
HILEN_CALL void hilen_atomic_clone(void *value);
HILEN_CALL void hilen_atomic_drop(void *value);

typedef enum hilen_task_mode : uint8_t {
    HILEN_LAZY,
    HILEN_SCOPED,
    HILEN_DETACHED
} hilen_task_mode;

typedef void (HILEN_CALL *hilen_task_fn)(void *work, void *output);

HILEN_CALL int64_t hilen_task_new(int32_t mode, const hilen_type *type, const void *work,
                       const hilen_type *output, hilen_task_fn run);
HILEN_CALL int64_t hilen_task_new_moving(int32_t mode, const hilen_type *type, const void *work,
                       const hilen_type *output, hilen_task_fn run);
HILEN_CALL void hilen_task_clone(int64_t id);
HILEN_CALL void hilen_task_drop(int64_t id);
HILEN_CALL void hilen_task_cancel(int64_t id);
HILEN_CALL bool hilen_task_wait_for(int64_t id, double seconds);
typedef void *HilenGate;
typedef void *HilenSlot;
HILEN_CALL HilenGate hl_semaphore(int64_t count);
HILEN_CALL HilenSlot hl_permit(HilenGate gate, int32_t wait);
HILEN_CALL void hl_gate_clone(HilenGate gate);
HILEN_CALL void hl_gate_drop(HilenGate gate);
HILEN_CALL void hl_slot_clone(HilenSlot slot);
HILEN_CALL void hl_slot_drop(HilenSlot slot);
HILEN_CALL bool hilen_task_finished(int64_t id);
typedef enum HTaskResult : uint8_t {
    H_TASK_READY,
    H_TASK_CANCELLED,
    H_TASK_TAKEN
} HTaskResult;

HILEN_CALL HTaskResult hilen_task_result(int64_t id, void *output, int32_t interruptible);
HILEN_CALL void hilen_task_wait(int64_t id, void *output, int32_t interruptible);
// Waits too, and tells if the task has a result, a cancelled one has none.
HILEN_CALL bool hilen_task_finish(int64_t id, void *output, int32_t interruptible);
HILEN_CALL bool hilen_task_cancelled();
HILEN_CALL bool hilen_task_pause(double seconds, int32_t interruptible);
HILEN_CALL bool hilen_task_running();
HILEN_CALL void hilen_task_park(const _Atomic uint64_t *signal, uint64_t observed, int32_t interruptible);
HILEN_CALL void hilen_task_notify();
HILEN_CALL void hilen_task_park_until(const _Atomic uint64_t *signal, double deadline);

#endif
