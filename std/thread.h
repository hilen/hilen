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
int64_t hilen_channel(const hilen_type *type);
bool hilen_send(int64_t id, const void *value);
bool hilen_receive(int64_t id, void *result, bool wait);
void hilen_close(int64_t id);
float hilen_atomic_add_f32(_Atomic float *cell, float amount);
double hilen_atomic_add_f64(_Atomic double *cell, double amount);
void *hilen_atomic_alloc(size_t bytes);
void hilen_atomic_clone(void *value);
void hilen_atomic_drop(void *value);

#endif
