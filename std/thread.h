#ifndef MATH_THREAD_H
#define MATH_THREAD_H

#include <stddef.h>

#include "array.h"

typedef void (*math_worker)(void *input, void *work, void *result);

void math_shared_clone(int64_t id);
void math_shared_drop(int64_t id);
int64_t math_spawn(const math_type *input_type, const void *input, const math_type *work_type,
                   const void *work, const math_type *result_type, math_worker run);
void math_join(int64_t id, void *result);
bool math_finished(int64_t id);
int64_t math_mutex(const math_type *type, const void *value);
void math_mutex_load(int64_t id, void *result);
void *math_lock(int64_t id);
void math_unlock(int64_t id);
int64_t math_channel(const math_type *type);
bool math_send(int64_t id, const void *value);
bool math_receive(int64_t id, void *result, bool wait);
void math_close(int64_t id);
float math_atomic_add_f32(_Atomic float *cell, float amount);
double math_atomic_add_f64(_Atomic double *cell, double amount);
void *math_atomic_alloc(size_t bytes);
void math_atomic_clone(void *value);
void math_atomic_drop(void *value);

#endif
