#define _POSIX_C_SOURCE 200809L

#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"
#include "print.h"
#include "thread.h"

typedef struct Shared {
    _Atomic size_t refs;
    void (*destroy)(void *);
} Shared;

static void check(int status) {
    if (status != 0) {
        hilen_stop("thread operation failed");
    }
}

static void *allocate(size_t size) {
    void *ptr = calloc(1, size ? size : 1);
    if (!ptr) {
        hilen_stop("out of memory");
    }
    hilen_live++;
    return ptr;
}

static void dispose(void *ptr) {
    hilen_live--;
    free(ptr);
}

static void *create(size_t size, void (*destroy)(void *)) {
    Shared *shared = allocate(size);
    shared->refs = 1;
    shared->destroy = destroy;
    return shared;
}

void hilen_shared_clone(int64_t id) {
    Shared *shared = (Shared *)(intptr_t)id;
    shared->refs++;
}

void hilen_shared_drop(int64_t id) {
    Shared *shared = (Shared *)(intptr_t)id;
    if (shared->refs-- == 1) {
        if (shared->destroy) {
            shared->destroy(shared);
        }
        dispose(shared);
    }
}

static void copy(const hilen_type *type, void *to, const void *from) {
    memcpy(to, from, (size_t)type->size);
    if (type->clone) {
        type->clone(to, type->inner);
    }
}

static void *keep(const hilen_type *type, const void *from) {
    void *value = allocate((size_t)type->size);
    copy(type, value, from);
    return value;
}

static void release(const hilen_type *type, void *value) {
    if (type->release) {
        type->release(value, type->inner);
    }
    dispose(value);
}

typedef struct Worker {
    Shared shared;
    pthread_t thread;
    pthread_mutex_t lock;
    bool joined;
    _Atomic bool finished;
    hilen_worker run;
    const hilen_type *input_type;
    const hilen_type *work_type;
    const hilen_type *result_type;
    void *input;
    void *work;
    void *result;
} Worker;

static void *start(void *ptr) {
    Worker *job = ptr;
    job->run(job->input, job->work, job->result);
    release(job->input_type, job->input);
    release(job->work_type, job->work);
    hilen_print_worker_end();
    job->finished = true;
    return nullptr;
}

static void finish(Worker *job) {
    check(pthread_mutex_lock(&job->lock));
    if (!job->joined) {
        check(pthread_join(job->thread, nullptr));
        job->joined = true;
    }
    check(pthread_mutex_unlock(&job->lock));
}

static void destroy_worker(void *ptr) {
    Worker *job = ptr;
    finish(job);
    release(job->result_type, job->result);
    check(pthread_mutex_destroy(&job->lock));
}

int64_t hilen_spawn(const hilen_type *input_type, const void *input, const hilen_type *work_type,
                   const void *work, const hilen_type *result_type, hilen_worker run) {
    Worker *job = create(sizeof(Worker), destroy_worker);
    check(pthread_mutex_init(&job->lock, nullptr));
    job->run = run;
    job->input_type = input_type;
    job->work_type = work_type;
    job->result_type = result_type;
    job->input = keep(input_type, input);
    job->work = keep(work_type, work);
    job->result = allocate((size_t)result_type->size);
    check(pthread_create(&job->thread, nullptr, start, job));
    return (intptr_t)job;
}

void hilen_join(int64_t id, void *result) {
    Worker *job = (Worker *)(intptr_t)id;
    finish(job);
    copy(job->result_type, result, job->result);
}

bool hilen_finished(int64_t id) {
    Worker *job = (Worker *)(intptr_t)id;
    return job->finished;
}

typedef struct Locked {
    Shared shared;
    pthread_mutex_t lock;
    const hilen_type *type;
    void *value;
} Locked;

static void destroy_mutex(void *ptr) {
    Locked *box = ptr;
    release(box->type, box->value);
    check(pthread_mutex_destroy(&box->lock));
}

int64_t hilen_mutex(const hilen_type *type, const void *value) {
    Locked *box = create(sizeof(Locked), destroy_mutex);
    pthread_mutexattr_t attr = {};
    check(pthread_mutexattr_init(&attr));
    check(pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_ERRORCHECK));
    check(pthread_mutex_init(&box->lock, &attr));
    check(pthread_mutexattr_destroy(&attr));
    box->type = type;
    box->value = keep(type, value);
    return (intptr_t)box;
}

void *hilen_lock(int64_t id) {
    Locked *box = (Locked *)(intptr_t)id;
    check(pthread_mutex_lock(&box->lock));
    return box->value;
}

void hilen_unlock(int64_t id) {
    Locked *box = (Locked *)(intptr_t)id;
    check(pthread_mutex_unlock(&box->lock));
}

void hilen_mutex_load(int64_t id, void *result) {
    Locked *box = (Locked *)(intptr_t)id;
    copy(box->type, result, hilen_lock(id));
    hilen_unlock(id);
}

typedef struct Message {
    struct Message *next;
    alignas(max_align_t) unsigned char value[];
} Message;

typedef struct Queue {
    Shared shared;
    pthread_mutex_t lock;
    pthread_cond_t ready;
    const hilen_type *type;
    Message *first;
    Message *last;
    bool closed;
} Queue;

static void destroy_queue(void *ptr) {
    Queue *queue = ptr;
    while (queue->first) {
        Message *message = queue->first;
        queue->first = message->next;
        if (queue->type->release) {
            queue->type->release(message->value, queue->type->inner);
        }
        dispose(message);
    }
    check(pthread_cond_destroy(&queue->ready));
    check(pthread_mutex_destroy(&queue->lock));
}

int64_t hilen_channel(const hilen_type *type) {
    Queue *queue = create(sizeof(Queue), destroy_queue);
    check(pthread_mutex_init(&queue->lock, nullptr));
    check(pthread_cond_init(&queue->ready, nullptr));
    queue->type = type;
    return (intptr_t)queue;
}

bool hilen_send(int64_t id, const void *value) {
    Queue *queue = (Queue *)(intptr_t)id;
    Message *message = allocate(sizeof(Message) + (size_t)queue->type->size);
    copy(queue->type, message->value, value);
    check(pthread_mutex_lock(&queue->lock));
    if (queue->closed) {
        check(pthread_mutex_unlock(&queue->lock));
        if (queue->type->release) {
            queue->type->release(message->value, queue->type->inner);
        }
        dispose(message);
        return false;
    }
    if (queue->last) {
        queue->last->next = message;
    } else {
        queue->first = message;
    }
    queue->last = message;
    check(pthread_cond_signal(&queue->ready));
    check(pthread_mutex_unlock(&queue->lock));
    return true;
}

bool hilen_receive(int64_t id, void *result, bool wait) {
    Queue *queue = (Queue *)(intptr_t)id;
    check(pthread_mutex_lock(&queue->lock));
    while (wait && !queue->first && !queue->closed) {
        check(pthread_cond_wait(&queue->ready, &queue->lock));
    }
    Message *message = queue->first;
    if (message) {
        queue->first = message->next;
        if (!queue->first) {
            queue->last = nullptr;
        }
    }
    check(pthread_mutex_unlock(&queue->lock));
    if (!message) {
        return false;
    }
    memcpy(result, message->value, (size_t)queue->type->size);
    dispose(message);
    return true;
}

void hilen_close(int64_t id) {
    Queue *queue = (Queue *)(intptr_t)id;
    check(pthread_mutex_lock(&queue->lock));
    queue->closed = true;
    check(pthread_cond_broadcast(&queue->ready));
    check(pthread_mutex_unlock(&queue->lock));
}

typedef struct AtomicOwner {
    alignas(_Atomic(unsigned __int128)) _Atomic size_t refs;
} AtomicOwner;

void *hilen_atomic_alloc(size_t bytes) {
    AtomicOwner *owner = allocate(sizeof(AtomicOwner) + bytes);
    owner->refs = 1;
    return owner + 1;
}

void hilen_atomic_clone(void *value) {
    AtomicOwner *owner = (AtomicOwner *)value - 1;
    owner->refs++;
}

void hilen_atomic_drop(void *value) {
    AtomicOwner *owner = (AtomicOwner *)value - 1;
    if (owner->refs-- == 1) {
        dispose(owner);
    }
}

float hilen_atomic_add_f32(_Atomic float *cell, float amount) {
    float old = atomic_load(cell);
    while (!atomic_compare_exchange_weak(cell, &old, old + amount)) {
    }
    return old;
}

double hilen_atomic_add_f64(_Atomic double *cell, double amount) {
    double old = atomic_load(cell);
    while (!atomic_compare_exchange_weak(cell, &old, old + amount)) {
    }
    return old;
}
