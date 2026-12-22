#define _DARWIN_C_SOURCE
#define _XOPEN_SOURCE 700
#define _DEFAULT_SOURCE

#include <errno.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "memory.h"
#include "print.h"
#include "stack.h"
#include "system.h"
#include "thread.h"
#include "time.h"

typedef struct Job {
    hilen_task_mode mode;
    hilen_task_fn run;
    const hilen_type *type;
    const hilen_type *output;
    void *work;
    void *result;
    size_t handles;
    bool started;
    bool done;
    bool cancel;
    struct Job *next;
} Job;

typedef struct Fiber {
    Job *job;
    HilenStack *stack;
    Job *waiting;
    double deadline;
    const _Atomic uint64_t *signal;
    uint64_t observed;
    bool interruptible;
    bool finished;
    struct Fiber *next;
} Fiber;

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t ready = PTHREAD_COND_INITIALIZER;
static pthread_t *workers = nullptr;
static size_t count = 0;
static size_t active = 0;
static bool stopping = false;
static Job *first = nullptr;
static Job *last = nullptr;

static thread_local Fiber *current = nullptr;

static void check(int status) {
    if (status != 0) {
        hilen_stop("task operation failed");
    }
}

static void *allocate(size_t bytes) {
    void *value = calloc(1, bytes ? bytes : 1);
    if (!value) {
        hilen_stop("out of memory");
    }
    hilen_live++;
    return value;
}

static void dispose(void *value) {
    hilen_live--;
    free(value);
}

static void copy(const hilen_type *type, void *to, const void *from) {
    memcpy(to, from, type->size);
    if (type->clone) {
        type->clone(to, type->inner);
    }
}

static void release(const hilen_type *type, void *value) {
    if (type->release) {
        type->release(value, type->inner);
    }
    dispose(value);
}

static void destroy(Job *job) {
    if (job->work) {
        release(job->type, job->work);
    }
    if (job->output) {
        release(job->output, job->result);
    }
    dispose(job);
}

static bool cancelled(Job *job) {
    return job->cancel || stopping;
}

HILEN_CALL bool hilen_task_cancelled() {
    if (!current) {
        return false;
    }
    check(pthread_mutex_lock(&lock));
    bool stop = cancelled(current->job);
    check(pthread_mutex_unlock(&lock));
    return stop;
}

HILEN_CALL bool hilen_task_pause(double seconds, int32_t interruptible) {
    if (!current) {
        return false;
    }
    current->deadline = hilen_clock() + seconds;
    current->interruptible = interruptible;
    hilen_stack_leave();
    return true;
}

HILEN_CALL bool hilen_task_running() {
    return current != nullptr;
}

HILEN_CALL void hilen_task_park(const _Atomic uint64_t *signal, uint64_t observed, int32_t interruptible) {
    current->deadline = 0;
    current->signal = signal;
    current->observed = observed;
    current->interruptible = interruptible;
    hilen_stack_leave();
    current->signal = nullptr;
}

HILEN_CALL void hilen_task_park_until(const _Atomic uint64_t *signal, double deadline) {
    current->deadline = deadline;
    current->signal = signal;
    current->observed = 0;
    current->interruptible = true;
    hilen_stack_leave();
    current->signal = nullptr;
}

HILEN_CALL void hilen_task_notify() {
    check(pthread_mutex_lock(&lock));
    check(pthread_cond_broadcast(&ready));
    check(pthread_mutex_unlock(&lock));
}

static void execute(Job *job) {
    job->run(job->work, job->result);
    release(job->type, job->work);
    job->work = nullptr;
}

static void enter() {
    if (!hilen_task_cancelled()) {
        execute(current->job);
    }
    current->finished = true;
}

static Fiber *start(Job *job) {
    Fiber *fiber = allocate(sizeof(Fiber));
    fiber->job = job;
    fiber->stack = hilen_stack_new(enter);
    return fiber;
}

static void wait_until(double delay) {
    if (delay < 0) {
        check(pthread_cond_wait(&ready, &lock));
        return;
    }
    if (delay > 3600) {
        delay = 3600;
    }
    struct timespec until = {};
    clock_gettime(CLOCK_REALTIME, &until);
    until.tv_sec += (time_t)delay;
    until.tv_nsec += (long)((delay - (time_t)delay) * 1e9);
    if (until.tv_nsec >= 1000000000) {
        until.tv_nsec -= 1000000000;
        until.tv_sec++;
    }
    int status = pthread_cond_timedwait(&ready, &lock, &until);
    if (status != ETIMEDOUT) {
        check(status);
    }
}

static Fiber *take_ready(Fiber **parked, double *delay) {
    double now = hilen_clock();
    for (Fiber **link = parked; *link; link = &(*link)->next) {
        Fiber *fiber = *link;
        bool wake = fiber->waiting ? (fiber->waiting->done || (fiber->deadline > 0 && fiber->deadline <= now)) : fiber->deadline <= now;
        if (fiber->signal) {
            wake = *fiber->signal != fiber->observed || (fiber->deadline > 0 && wake);
        }
        if (wake || (fiber->interruptible && cancelled(fiber->job))) {
            *link = fiber->next;
            return fiber;
        }
        if (((!fiber->waiting && !fiber->signal) || fiber->deadline > 0) &&
            (*delay < 0 || fiber->deadline - now < *delay)) {
            *delay = fiber->deadline - now;
        }
    }
    return nullptr;
}

static void *worker(void *unused) {
    Fiber *parked = nullptr;
    hilen_stack_watch();
    check(pthread_mutex_lock(&lock));
    while (!stopping || active) {
        double delay = -1;
        Fiber *fiber = take_ready(&parked, &delay);
        if (!fiber && !first) {
            wait_until(delay);
            continue;
        }
        if (!fiber) {
            Job *job = first;
            first = job->next;
            if (!first) {
                last = nullptr;
            }
            check(pthread_mutex_unlock(&lock));
            fiber = start(job);
        } else {
            check(pthread_mutex_unlock(&lock));
        }
        current = fiber;
        hilen_stack_enter(fiber->stack);
        current = nullptr;
        if (!fiber->finished) {
            fiber->next = parked;
            parked = fiber;
            check(pthread_mutex_lock(&lock));
            continue;
        }
        Job *job = fiber->job;
        hilen_stack_drop(fiber->stack);
        dispose(fiber);
        check(pthread_mutex_lock(&lock));
        job->done = true;
        active--;
        bool free_job = !job->handles;
        check(pthread_cond_broadcast(&ready));
        if (free_job) {
            check(pthread_mutex_unlock(&lock));
            destroy(job);
            check(pthread_mutex_lock(&lock));
        }
    }
    check(pthread_mutex_unlock(&lock));
    hilen_print_worker_end();
    hilen_stack_unwatch();
    return nullptr;
}

static void shutdown_pool() {
    if (current) {
        return;
    }
    check(pthread_mutex_lock(&lock));
    stopping = true;
    check(pthread_cond_broadcast(&ready));
    check(pthread_mutex_unlock(&lock));
    for (size_t i = 0; i < count; i++) {
        check(pthread_join(workers[i], nullptr));
    }
    free(workers);
}

static void start_pool() {
    long limit = (long)hilen_processors();
    const char *setting = getenv("HILEN_WORKERS");
    if (setting) {
        char *end = nullptr;
        limit = strtol(setting, &end, 10);
        if (*end || limit < 1 || limit > 65536) {
            hilen_stop("HILEN_WORKERS needs a number from 1 to 65536");
        }
    }
    count = limit > 0 ? (size_t)limit : 1;
    workers = calloc(count, sizeof(pthread_t));
    if (!workers) {
        hilen_stop("out of memory");
    }
    for (size_t i = 0; i < count; i++) {
        check(pthread_create(&workers[i], nullptr, worker, nullptr));
    }
    check(atexit(shutdown_pool));
}

HILEN_CALL int64_t hilen_task_new(int32_t mode, const hilen_type *type, const void *work,
                       const hilen_type *output, hilen_task_fn run) {
    Job *job = allocate(sizeof(Job));
    job->mode = mode;
    job->handles = 1;
    job->type = type;
    job->output = output;
    job->run = run;
    job->work = allocate(type->size);
    copy(type, job->work, work);
    if (output) {
        job->result = allocate(output->size);
    }
    if (mode != HILEN_LAZY) {
        job->started = true;
        check(pthread_mutex_lock(&lock));
        if (!workers) {
            start_pool();
        }
        active++;
        if (last) {
            last->next = job;
        } else {
            first = job;
        }
        last = job;
        check(pthread_cond_broadcast(&ready));
        check(pthread_mutex_unlock(&lock));
    }
    return (intptr_t)job;
}

HILEN_CALL void hilen_task_clone(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    job->handles++;
    check(pthread_mutex_unlock(&lock));
}

HILEN_CALL bool hilen_task_finished(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    bool done = job->done;
    check(pthread_mutex_unlock(&lock));
    return done;
}

HILEN_CALL void hilen_task_cancel(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    if (!job->done) job->cancel = true;
    check(pthread_cond_broadcast(&ready));
    check(pthread_mutex_unlock(&lock));
}

HILEN_CALL bool hilen_task_wait_for(int64_t id, double seconds) {
    Job *job = (Job *)(intptr_t)id;
    double end = hilen_clock() + seconds;
    check(pthread_mutex_lock(&lock));
    while (!job->done && !job->cancel && !(current && cancelled(current->job))) {
        double left = end - hilen_clock();
        if (!(left > 0)) {
            job->cancel = true;
            check(pthread_cond_broadcast(&ready));
            break;
        }
        if (!current) {
            wait_until(left);
        } else {
            current->waiting = job;
            current->deadline = end;
            current->interruptible = true;
            check(pthread_mutex_unlock(&lock));
            hilen_stack_leave();
            current->waiting = nullptr;
            current->deadline = 0;
            check(pthread_mutex_lock(&lock));
        }
    }
    bool success = job->done && !job->cancel;
    check(pthread_mutex_unlock(&lock));
    return success;
}

static void wait_job(Job *job, bool interruptible) {
    while (!job->done) {
        if (!current) {
            check(pthread_cond_wait(&ready, &lock));
        } else {
            if (interruptible && cancelled(current->job)) {
                break;
            }
            current->deadline = 0;
            current->waiting = job;
            current->interruptible = interruptible;
            check(pthread_mutex_unlock(&lock));
            hilen_stack_leave();
            current->waiting = nullptr;
            check(pthread_mutex_lock(&lock));
        }
    }
}

HILEN_CALL bool hilen_task_finish(int64_t id, void *output, int32_t interruptible) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    if (!job->started) {
        job->started = true;
        check(pthread_mutex_unlock(&lock));
        if (!hilen_task_cancelled()) {
            execute(job);
        }
        check(pthread_mutex_lock(&lock));
        job->done = true;
        check(pthread_cond_broadcast(&ready));
    }
    wait_job(job, interruptible);
    bool done = job->done;
    check(pthread_mutex_unlock(&lock));
    if (done && output && job->cancel) return false;
    if (done && output) {
        copy(job->output, output, job->result);
    }
    return true;
}

HILEN_CALL void hilen_task_wait(int64_t id, void *output, int32_t interruptible) {
    if (!hilen_task_finish(id, output, interruptible)) hilen_stop("cancelled task has no result");
}

HILEN_CALL void hilen_task_drop(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    if (job->handles == 1 && job->mode == HILEN_SCOPED && !job->done) {
        job->cancel = true;
        check(pthread_cond_broadcast(&ready));
        wait_job(job, false);
    }
    bool free_job = !--job->handles && (!job->started || job->done);
    check(pthread_mutex_unlock(&lock));
    if (free_job) {
        destroy(job);
    }
}
