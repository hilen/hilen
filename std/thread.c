#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "hilen_sync.h"
#include "memory.h"
#include "print.h"
#include "thread.h"
#include "stack.h"

typedef struct Shared {
    _Atomic size_t refs;
    void (*destroy)(void*);
} Shared;

static void check(int status) {
    if (status != 0) {
        hilen_stop("thread operation failed");
    }
}

static void* allocate(size_t size) {
    void* ptr = calloc(1, size ? size : 1);
    if (!ptr) {
        hilen_stop("out of memory");
    }
    hilen_live++;
    return ptr;
}

static void dispose(void* ptr) {
    hilen_live--;
    free(ptr);
}

typedef struct Monitor {
    pthread_mutex_t lock;
    pthread_cond_t available;
} Monitor;

HILEN_CALL HilenMonitor hilen_monitor_new(void) {
    Monitor* m = allocate(sizeof(Monitor));
    check(pthread_mutex_init(&m->lock, nullptr));
    check(pthread_cond_init(&m->available, nullptr));
    return m;
}

HILEN_CALL void hilen_monitor_drop(HilenMonitor monitor) {
    Monitor* m = monitor;
    check(pthread_cond_destroy(&m->available));
    check(pthread_mutex_destroy(&m->lock));
    dispose(m);
}

HILEN_CALL void hilen_monitor_lock(HilenMonitor monitor) {
    Monitor* m = monitor;
    check(pthread_mutex_lock(&m->lock));
}

HILEN_CALL void hilen_monitor_unlock(HilenMonitor monitor) {
    Monitor* m = monitor;
    check(pthread_mutex_unlock(&m->lock));
}

HILEN_CALL int64_t hilen_monitor_deadline(int32_t milliseconds) {
    struct timespec now = {0};
    check(clock_gettime(CLOCK_REALTIME, &now));
    return (int64_t)now.tv_sec * 1000000000 + now.tv_nsec + (int64_t)milliseconds * 1000000;
}

HILEN_CALL bool hilen_monitor_wait(HilenMonitor monitor, int64_t deadline) {
    Monitor* m = monitor;
    struct timespec end = {.tv_sec = deadline / 1000000000, .tv_nsec = deadline % 1000000000};
    int status = pthread_cond_timedwait(&m->available, &m->lock, &end);
    if (status == ETIMEDOUT) return false;
    check(status);
    return true;
}

HILEN_CALL void hilen_monitor_signal(HilenMonitor monitor) {
    Monitor* m = monitor;
    check(pthread_cond_signal(&m->available));
}

typedef struct NativeThread {
    pthread_t thread;
    HilenThreadFn run;
    void* input;
    _Atomic uint64_t done;
} NativeThread;

static void* run_native(void* arg) {
    NativeThread* task = arg;
    task->run(task->input);
    task->done = 1;
    hilen_task_notify();
    return nullptr;
}

HILEN_CALL bool hilen_run_blocking(HilenThreadFn run, HilenThreadFn interrupt, void* input) {
    if (!hilen_task_running()) {
        run(input);
        return true;
    }
    NativeThread* task = allocate(sizeof(NativeThread));
    task->run = run;
    task->input = input;
    if (pthread_create(&task->thread, nullptr, run_native, task)) {
        dispose(task);
        return false;
    }
    if (!task->done) hilen_task_park(&task->done, 0, true);
    if (!task->done) {
        interrupt(input);
        // The worker still owns the input until it acknowledges cancellation.
        hilen_task_park(&task->done, 0, false);
    }
    check(pthread_join(task->thread, nullptr));
    dispose(task);
    return true;
}

static thread_local char thread_error[1024] = {0};

HILEN_CALL void hilen_set_thread_error(const char* reason) {
    size_t size = strnlen(reason, sizeof(thread_error) - 1);
    memcpy(thread_error, reason, size);
    thread_error[size] = 0;
}

HILEN_CALL const char* hilen_thread_error(void) {
    return thread_error;
}

static void* create(size_t size, void (*destroy)(void*)) {
    Shared* shared = allocate(size);
    shared->refs = 1;
    shared->destroy = destroy;
    return shared;
}

HILEN_CALL void hilen_shared_clone(int64_t id) {
    Shared* shared = (Shared*)(intptr_t)id;
    shared->refs++;
}

HILEN_CALL void hilen_shared_drop(int64_t id) {
    Shared* shared = (Shared*)(intptr_t)id;
    if (shared->refs-- == 1) {
        if (shared->destroy) {
            shared->destroy(shared);
        }
        dispose(shared);
    }
}

static void copy(const hilen_type* type, void* to, const void* from) {
    memcpy(to, from, (size_t)type->size);
    if (type->clone) {
        type->clone(to, type->inner);
    }
}

static void* keep(const hilen_type* type, const void* from) {
    void* value = allocate((size_t)type->size);
    copy(type, value, from);
    return value;
}

static void release(const hilen_type* type, void* value) {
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
    const hilen_type* input_type;
    const hilen_type* work_type;
    const hilen_type* result_type;
    void* input;
    void* work;
    void* result;
} Worker;

static void* start(void* ptr) {
    Worker* job = ptr;
    hilen_stack_watch();
    job->run(job->input, job->work, job->result);
    release(job->input_type, job->input);
    release(job->work_type, job->work);
    hilen_print_worker_end();
    hilen_stack_unwatch();
    job->finished = true;
    return nullptr;
}

static void finish(Worker* job) {
    check(pthread_mutex_lock(&job->lock));
    if (!job->joined) {
        check(pthread_join(job->thread, nullptr));
        job->joined = true;
    }
    check(pthread_mutex_unlock(&job->lock));
}

static void destroy_worker(void* ptr) {
    Worker* job = ptr;
    finish(job);
    release(job->result_type, job->result);
    check(pthread_mutex_destroy(&job->lock));
}

HILEN_CALL int64_t hilen_spawn(const hilen_type* input_type, const void* input, const hilen_type* work_type,
                   const void* work, const hilen_type* result_type, hilen_worker run) {
    Worker* job = create(sizeof(Worker), destroy_worker);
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

HILEN_CALL void hilen_join(int64_t id, void* result) {
    Worker* job = (Worker*)(intptr_t)id;
    finish(job);
    copy(job->result_type, result, job->result);
}

HILEN_CALL bool hilen_finished(int64_t id) {
    Worker* job = (Worker*)(intptr_t)id;
    return job->finished;
}

typedef struct Waiters {
    pthread_mutex_t lock;
    pthread_cond_t ready;
    _Atomic uint64_t signal;
    size_t parked;
} Waiters;

static void init_waiters(Waiters* set) {
    check(pthread_mutex_init(&set->lock, nullptr));
    check(pthread_cond_init(&set->ready, nullptr));
}

static void destroy_waiters(Waiters* set) {
    check(pthread_cond_destroy(&set->ready));
    check(pthread_mutex_destroy(&set->lock));
}

static void wake(Waiters* set, bool all) {
    if (set->parked) {
        set->signal++;
        hilen_task_notify();
    }
    check(all ? pthread_cond_broadcast(&set->ready) : pthread_cond_signal(&set->ready));
}

static bool wait_for_change(Waiters* set, bool interruptible) {
    if (!hilen_task_running()) {
        check(pthread_cond_wait(&set->ready, &set->lock));
        return true;
    }
    if (interruptible && hilen_task_cancelled()) {
        return false;
    }
    // A notification between unlocking and parking must still wake the task.
    uint64_t observed = set->signal;
    set->parked++;
    check(pthread_mutex_unlock(&set->lock));
    hilen_task_park(&set->signal, observed, interruptible);
    check(pthread_mutex_lock(&set->lock));
    set->parked--;
    return !interruptible || !hilen_task_cancelled();
}

typedef struct Locked {
    Shared shared;
    Waiters waiters;
    bool held;
    const hilen_type* type;
    void* value;
} Locked;

static void destroy_mutex(void* ptr) {
    Locked* box = ptr;
    release(box->type, box->value);
    destroy_waiters(&box->waiters);
}

HILEN_CALL int64_t hilen_mutex(const hilen_type* type, const void* value) {
    Locked* box = create(sizeof(Locked), destroy_mutex);
    init_waiters(&box->waiters);
    box->type = type;
    box->value = keep(type, value);
    return (intptr_t)box;
}

static bool enter(Waiters* set, bool wait) {
    int status = wait ? pthread_mutex_lock(&set->lock) : pthread_mutex_trylock(&set->lock);
    if (!wait && status == EBUSY) {
        return false;
    }
    check(status);
    return true;
}

static bool acquire(Locked* box, bool wait, bool interruptible) {
    Waiters* set = &box->waiters;
    if (!enter(set, wait)) {
        return false;
    }
    while (box->held) {
        if (!wait || !wait_for_change(set, interruptible)) {
            check(pthread_mutex_unlock(&set->lock));
            return false;
        }
    }
    // Several tasks can run on one thread while a guard owns the value.
    box->held = true;
    check(pthread_mutex_unlock(&set->lock));
    return true;
}

HILEN_CALL void* hilen_lock(int64_t id) {
    Locked* box = (Locked*)(intptr_t)id;
    acquire(box, true, false);
    return box->value;
}

HILEN_CALL void hilen_unlock(int64_t id) {
    Locked* box = (Locked*)(intptr_t)id;
    check(pthread_mutex_lock(&box->waiters.lock));
    box->held = false;
    wake(&box->waiters, false);
    check(pthread_mutex_unlock(&box->waiters.lock));
}

HILEN_CALL void hilen_mutex_load(int64_t id, void* result) {
    Locked* box = (Locked*)(intptr_t)id;
    copy(box->type, result, hilen_lock(id));
    hilen_unlock(id);
}

HILEN_CALL int64_t hilen_guard(int64_t id, int32_t wait, int32_t interruptible) {
    if (!acquire((Locked*)(intptr_t)id, wait, interruptible)) {
        return 0;
    }
    hilen_shared_clone(id);
    return id;
}

HILEN_CALL void hilen_guard_drop(int64_t id) {
    hilen_unlock(id);
    hilen_shared_drop(id);
}

HILEN_CALL void* hilen_guard_value(int64_t id) {
    Locked* box = (Locked*)(intptr_t)id;
    return box->value;
}

HILEN_CALL void hilen_guard_load(int64_t id, void* result) {
    Locked* box = (Locked*)(intptr_t)id;
    copy(box->type, result, box->value);
}

HILEN_CALL void hilen_guard_store(int64_t id, const void* value) {
    Locked* box = (Locked*)(intptr_t)id;
    void* old = box->value;
    box->value = keep(box->type, value);
    release(box->type, old);
}

typedef struct Message {
    struct Message* next;
    alignas(max_align_t) unsigned char value[];
} Message;

typedef struct Queue {
    Shared shared;
    Waiters waiters;
    const hilen_type* type;
    Message* first;
    Message* last;
    bool closed;
} Queue;

static Message* copy_message(const hilen_type* type, const void* value) {
    Message* message = allocate(sizeof(Message) + (size_t)type->size);
    copy(type, message->value, value);
    return message;
}

static void drop_message(const hilen_type* type, Message* message) {
    if (type->release) {
        type->release(message->value, type->inner);
    }
    dispose(message);
}

static void destroy_queue(void* ptr) {
    Queue* queue = ptr;
    while (queue->first) {
        Message* message = queue->first;
        queue->first = message->next;
        drop_message(queue->type, message);
    }
    destroy_waiters(&queue->waiters);
}

HILEN_CALL int64_t hilen_channel(const hilen_type* type) {
    Queue* queue = create(sizeof(Queue), destroy_queue);
    init_waiters(&queue->waiters);
    queue->type = type;
    return (intptr_t)queue;
}

static void enqueue(Queue* queue, Message* message) {
    if (queue->last) {
        queue->last->next = message;
    } else {
        queue->first = message;
    }
    queue->last = message;
    hilen_notify_selectors();
    wake(&queue->waiters, false);
}

HILEN_CALL bool hilen_send(int64_t id, const void* value) {
    Queue* queue = (Queue*)(intptr_t)id;
    Message* message = copy_message(queue->type, value);
    check(pthread_mutex_lock(&queue->waiters.lock));
    if (queue->closed) {
        check(pthread_mutex_unlock(&queue->waiters.lock));
        drop_message(queue->type, message);
        return false;
    }
    enqueue(queue, message);
    check(pthread_mutex_unlock(&queue->waiters.lock));
    return true;
}

static bool dequeue(Queue* queue, void* result) {
    Message* message = queue->first;
    if (message) {
        queue->first = message->next;
        if (!queue->first) {
            queue->last = nullptr;
        }
    }
    check(pthread_mutex_unlock(&queue->waiters.lock));
    if (!message) {
        return false;
    }
    memcpy(result, message->value, (size_t)queue->type->size);
    dispose(message);
    return true;
}

HILEN_CALL bool hilen_receive(int64_t id, void* result, int32_t wait) {
    Queue* queue = (Queue*)(intptr_t)id;
    if (!enter(&queue->waiters, wait)) {
        return false;
    }
    while (wait && !queue->first && !queue->closed) {
        if (!wait_for_change(&queue->waiters, true)) {
            check(pthread_mutex_unlock(&queue->waiters.lock));
            return false;
        }
    }
    return dequeue(queue, result);
}

HILEN_CALL bool hilen_select_receive(int64_t id, void* output, bool* received) {
    Queue* queue = (Queue*)(intptr_t)id;
    check(pthread_mutex_lock(&queue->waiters.lock));
    if (!queue->first && !queue->closed) {
        check(pthread_mutex_unlock(&queue->waiters.lock));
        return false;
    }
    *received = dequeue(queue, output);
    return true;
}

HILEN_CALL void hilen_close(int64_t id) {
    Queue* queue = (Queue*)(intptr_t)id;
    check(pthread_mutex_lock(&queue->waiters.lock));
    queue->closed = true;
    hilen_notify_selectors();
    wake(&queue->waiters, true);
    check(pthread_mutex_unlock(&queue->waiters.lock));
}

typedef struct BroadcastReceiver {
    Queue queue;
    struct Broadcast* broadcast;
    struct BroadcastReceiver* next;
    struct BroadcastReceiver** link;
    uint64_t generation;
} BroadcastReceiver;

typedef struct Broadcast {
    Shared shared;
    pthread_mutex_t lock;
    const hilen_type* type;
    BroadcastReceiver* first;
    size_t count;
    uint64_t generation;
    bool closed;
} Broadcast;

static void destroy_broadcast(void* ptr) {
    Broadcast* broadcast = ptr;
    check(pthread_mutex_destroy(&broadcast->lock));
}

HILEN_CALL int64_t hilen_broadcast(const hilen_type* type) {
    Broadcast* broadcast = create(sizeof(Broadcast), destroy_broadcast);
    check(pthread_mutex_init(&broadcast->lock, nullptr));
    broadcast->type = type;
    return (intptr_t)broadcast;
}

static void destroy_broadcast_receiver(void* ptr) {
    BroadcastReceiver* receiver = ptr;
    Broadcast* broadcast = receiver->broadcast;
    check(pthread_mutex_lock(&broadcast->lock));
    *receiver->link = receiver->next;
    if (receiver->next) {
        receiver->next->link = receiver->link;
    }
    broadcast->count--;
    check(pthread_mutex_unlock(&broadcast->lock));
    destroy_queue(&receiver->queue);
    hilen_shared_drop((intptr_t)broadcast);
}

HILEN_CALL int64_t hilen_subscribe(int64_t id) {
    Broadcast* broadcast = (Broadcast*)(intptr_t)id;
    check(pthread_mutex_lock(&broadcast->lock));
    if (broadcast->closed) {
        check(pthread_mutex_unlock(&broadcast->lock));
        int64_t channel = hilen_channel(broadcast->type);
        hilen_close(channel);
        return channel;
    }
    BroadcastReceiver* receiver = create(sizeof(BroadcastReceiver), destroy_broadcast_receiver);
    init_waiters(&receiver->queue.waiters);
    receiver->queue.type = broadcast->type;
    receiver->broadcast = broadcast;
    receiver->generation = ++broadcast->generation;
    receiver->next = broadcast->first;
    receiver->link = &broadcast->first;
    if (receiver->next) {
        receiver->next->link = &receiver->next;
    }
    broadcast->first = receiver;
    broadcast->count++;
    hilen_shared_clone(id);
    check(pthread_mutex_unlock(&broadcast->lock));
    return (intptr_t)receiver;
}

HILEN_CALL bool hilen_broadcast_send(int64_t id, const void* value) {
    Broadcast* broadcast = (Broadcast*)(intptr_t)id;
    check(pthread_mutex_lock(&broadcast->lock));
    if (broadcast->closed) {
        check(pthread_mutex_unlock(&broadcast->lock));
        return false;
    }
    uint64_t generation = broadcast->generation;
    size_t count = broadcast->count;
    check(pthread_mutex_unlock(&broadcast->lock));

    // A value's clone or drop can call back into the broadcast.
    Message* messages = nullptr;
    for (size_t i = 0; i < count; i++) {
        Message* message = copy_message(broadcast->type, value);
        message->next = messages;
        messages = message;
    }

    check(pthread_mutex_lock(&broadcast->lock));
    bool sent = !broadcast->closed;
    if (sent) {
        for (BroadcastReceiver* receiver = broadcast->first; receiver; receiver = receiver->next) {
            if (receiver->generation > generation) {
                continue;
            }
            Message* message = messages;
            messages = message->next;
            message->next = nullptr;
            Queue* queue = &receiver->queue;
            check(pthread_mutex_lock(&queue->waiters.lock));
            enqueue(queue, message);
            check(pthread_mutex_unlock(&queue->waiters.lock));
        }
    }
    check(pthread_mutex_unlock(&broadcast->lock));

    while (messages) {
        Message* message = messages;
        messages = message->next;
        drop_message(broadcast->type, message);
    }
    return sent;
}

HILEN_CALL void hilen_broadcast_close(int64_t id) {
    Broadcast* broadcast = (Broadcast*)(intptr_t)id;
    check(pthread_mutex_lock(&broadcast->lock));
    broadcast->closed = true;
    for (BroadcastReceiver* receiver = broadcast->first; receiver; receiver = receiver->next) {
        hilen_close((intptr_t)&receiver->queue);
    }
    check(pthread_mutex_unlock(&broadcast->lock));
}

typedef struct AtomicOwner {
    alignas(_Atomic(unsigned __int128)) _Atomic size_t refs;
} AtomicOwner;

HILEN_CALL void* hilen_atomic_alloc(size_t bytes) {
    AtomicOwner* owner = allocate(sizeof(AtomicOwner) + bytes);
    owner->refs = 1;
    return owner + 1;
}

HILEN_CALL void hilen_atomic_clone(void* value) {
    AtomicOwner* owner = (AtomicOwner*)value - 1;
    owner->refs++;
}

HILEN_CALL void hilen_atomic_drop(void* value) {
    AtomicOwner* owner = (AtomicOwner*)value - 1;
    if (owner->refs-- == 1) {
        dispose(owner);
    }
}

HILEN_CALL float hilen_atomic_add_f32(_Atomic float* cell, float amount) {
    float old = atomic_load(cell);
    while (!atomic_compare_exchange_weak(cell, &old, old + amount)) {
    }
    return old;
}

HILEN_CALL double hilen_atomic_add_f64(_Atomic double* cell, double amount) {
    double old = atomic_load(cell);
    while (!atomic_compare_exchange_weak(cell, &old, old + amount)) {
    }
    return old;
}

typedef struct HilenSemaphore {
    Shared shared;
    Waiters waiters;
    int64_t available;
} HilenSemaphore;

typedef struct HilenPermit {
    Shared shared;
    HilenSemaphore* owner;
} HilenPermit;

static void destroy_semaphore(void* ptr) {
    HilenSemaphore* sem = ptr;
    destroy_waiters(&sem->waiters);
}

static void return_permit(void* ptr) {
    HilenSemaphore* sem = ((HilenPermit*)ptr)->owner;
    check(pthread_mutex_lock(&sem->waiters.lock));
    sem->available++;
    wake(&sem->waiters, false);
    check(pthread_mutex_unlock(&sem->waiters.lock));
    hilen_shared_drop((intptr_t)sem);
}

HILEN_CALL void hl_gate_clone(HilenGate gate) { hilen_shared_clone((intptr_t)gate); }
HILEN_CALL void hl_gate_drop(HilenGate gate) { if (gate) hilen_shared_drop((intptr_t)gate); }
HILEN_CALL void hl_slot_clone(HilenSlot slot) { hilen_shared_clone((intptr_t)slot); }
HILEN_CALL void hl_slot_drop(HilenSlot slot) { if (slot) hilen_shared_drop((intptr_t)slot); }

HILEN_CALL HilenGate hl_semaphore(int64_t count) {
    HilenSemaphore* sem = create(sizeof(HilenSemaphore), destroy_semaphore);
    init_waiters(&sem->waiters);
    sem->available = count;
    return sem;
}

HILEN_CALL HilenSlot hl_permit(HilenGate gate, int32_t wait) {
    HilenSemaphore* sem = gate;
    if (!enter(&sem->waiters, wait)) return 0;
    while (!sem->available) {
        if (!wait || !wait_for_change(&sem->waiters, true)) {
            check(pthread_mutex_unlock(&sem->waiters.lock));
            return 0;
        }
    }
    sem->available--;
    check(pthread_mutex_unlock(&sem->waiters.lock));
    HilenPermit* permit = create(sizeof(HilenPermit), return_permit);
    hl_gate_clone(gate);
    permit->owner = sem;
    return permit;
}

typedef struct ThreadSlot {
    struct ThreadSlot *next;
    const void *key;
    HilenThreadFn destroy;
    max_align_t data[];
} ThreadSlot;

static pthread_key_t slot_key;
static pthread_once_t slot_once = PTHREAD_ONCE_INIT;

static void clear_slots(void *head) {
    ThreadSlot *slot = head;
    while (slot) {
        ThreadSlot *next = slot->next;
        if (slot->destroy) slot->destroy(slot->data);
        free(slot);
        slot = next;
    }
}

static void create_slot_key(void) {
    check(pthread_key_create(&slot_key, clear_slots));
}

HILEN_CALL void* hilen_thread_slot(const void *key, size_t size, HilenThreadFn destroy) {
    check(pthread_once(&slot_once, create_slot_key));
    ThreadSlot *head = pthread_getspecific(slot_key);
    for (ThreadSlot *slot = head; slot; slot = slot->next) {
        if (slot->key == key) return slot->data;
    }
    if (size > SIZE_MAX - sizeof(ThreadSlot)) hilen_stop("thread storage too large");
    ThreadSlot *slot = calloc(1, sizeof(ThreadSlot) + size);
    if (!slot) hilen_stop("cannot allocate thread storage");
    slot->key = key;
    slot->next = head;
    slot->destroy = destroy;
    check(pthread_setspecific(slot_key, slot));
    return slot->data;
}
