#define _DARWIN_C_SOURCE
#define _XOPEN_SOURCE 700
#define _DEFAULT_SOURCE

#include <errno.h>
#include <pthread.h>
#include <stdatomic.h>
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
    bool move_result;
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
static _Atomic uint64_t selection_signal = 0;
static _Atomic size_t selectors = 0;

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
    if (job->result) {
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
    if (!current) {
        check(pthread_mutex_lock(&lock));
        while (*signal == observed) {
            check(pthread_cond_wait(&ready, &lock));
        }
        check(pthread_mutex_unlock(&lock));
        return;
    }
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

static void notify_locked(void) {
    if (selectors) selection_signal++;
    check(pthread_cond_broadcast(&ready));
}

HILEN_CALL void hilen_notify_selectors(void) {
    if (selectors) hilen_task_notify();
}

HILEN_CALL void hilen_task_notify() {
    check(pthread_mutex_lock(&lock));
    notify_locked();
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

static bool runnable(Fiber *fiber, double now) {
    if (fiber->interruptible && cancelled(fiber->job)) return true;
    if (fiber->deadline > 0 && fiber->deadline <= now) return true;
    if (fiber->waiting) return fiber->waiting->done;
    if (fiber->signal) return *fiber->signal != fiber->observed;
    return fiber->deadline <= now;
}

static Fiber *take_ready(Fiber **parked, double *delay) {
    double now = hilen_clock();
    for (Fiber **link = parked; *link; link = &(*link)->next) {
        Fiber *fiber = *link;
        if (runnable(fiber, now)) {
            *link = fiber->next;
            return fiber;
        }
        if (fiber->deadline > 0 && (*delay < 0 || fiber->deadline - now < *delay)) {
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
        notify_locked();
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
    notify_locked();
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

static int64_t new_task(int32_t mode, const hilen_type *type, const void *work,
                        const hilen_type *output, hilen_task_fn run, bool move_result) {
    Job *job = allocate(sizeof(Job));
    job->mode = mode;
    job->handles = 1;
    job->type = type;
    job->output = output;
    job->run = run;
    job->move_result = move_result;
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
        notify_locked();
        check(pthread_mutex_unlock(&lock));
    }
    return (intptr_t)job;
}

HILEN_CALL int64_t hilen_task_new(int32_t mode, const hilen_type *type, const void *work,
                       const hilen_type *output, hilen_task_fn run) {
    return new_task(mode, type, work, output, run, false);
}

HILEN_CALL int64_t hilen_task_new_moving(int32_t mode, const hilen_type *type, const void *work,
                       const hilen_type *output, hilen_task_fn run) {
    return new_task(mode, type, work, output, run, true);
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
    notify_locked();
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
            notify_locked();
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

HILEN_CALL HTaskResult hilen_task_result(int64_t id, void *output, int32_t interruptible) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    if (!job->started) {
        job->started = true;
        check(pthread_mutex_unlock(&lock));
        bool skip = hilen_task_cancelled();
        if (!skip) {
            execute(job);
        }
        check(pthread_mutex_lock(&lock));
        if (skip) job->cancel = true;
        job->done = true;
        notify_locked();
    }
    wait_job(job, interruptible);
    if (!job->done || !output || (interruptible && current && cancelled(current->job))) {
        check(pthread_mutex_unlock(&lock));
        return H_TASK_READY;
    }
    if (job->cancel) {
        check(pthread_mutex_unlock(&lock));
        return H_TASK_CANCELLED;
    }
    if (job->move_result) {
        void *result = job->result;
        job->result = nullptr;
        check(pthread_mutex_unlock(&lock));
        if (!result) return H_TASK_TAKEN;
        memcpy(output, result, job->output->size);
        dispose(result);
    } else {
        check(pthread_mutex_unlock(&lock));
        copy(job->output, output, job->result);
    }
    return H_TASK_READY;
}

HILEN_CALL bool hilen_task_finish(int64_t id, void *output, int32_t interruptible) {
    return hilen_task_result(id, output, interruptible) == H_TASK_READY;
}

HILEN_CALL void hilen_task_wait(int64_t id, void *output, int32_t interruptible) {
    HTaskResult result = hilen_task_result(id, output, interruptible);
    if (result == H_TASK_CANCELLED) hilen_stop("cancelled task has no result");
    if (result == H_TASK_TAKEN) hilen_stop("task result was already taken");
}

HILEN_CALL void hilen_task_drop(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    if (job->handles == 1 && job->mode == HILEN_SCOPED && !job->done) {
        job->cancel = true;
        notify_locked();
        wait_job(job, false);
    }
    bool free_job = !--job->handles && (!job->started || job->done);
    check(pthread_mutex_unlock(&lock));
    if (free_job) {
        destroy(job);
    }
}

static void wait_selection(uint64_t observed, double deadline, bool interruptible) {
    if (!current) {
        check(pthread_mutex_lock(&lock));
        while (selection_signal == observed) {
            double left = deadline ? deadline - hilen_clock() : -1;
            if (deadline && left <= 0) break;
            wait_until(left);
        }
        check(pthread_mutex_unlock(&lock));
        return;
    }
    current->deadline = deadline;
    current->signal = &selection_signal;
    current->observed = observed;
    current->interruptible = interruptible;
    hilen_stack_leave();
    current->signal = nullptr;
}

// Poll a lazy operation on its caller's thread, including nested selects.
static bool poll_job(HChoice *choice, double *deadline) {
    Job *job = (Job *)(intptr_t)choice->id;
    check(pthread_mutex_lock(&lock));
    if (!job->started) {
        job->started = true;
        check(pthread_mutex_unlock(&lock));
        choice->fiber = start(job);
    } else {
        bool done = job->done;
        bool resume = choice->fiber && runnable(choice->fiber, hilen_clock());
        check(pthread_mutex_unlock(&lock));
        if (!choice->fiber) return done;
        if (!resume) {
            double end = choice->fiber->deadline;
            if (end > 0 && (!*deadline || end < *deadline)) *deadline = end;
            return false;
        }
    }
    Fiber *parent = current;
    current = choice->fiber;
    hilen_stack_enter(current->stack);
    current = parent;
    if (!choice->fiber->finished) {
        double end = choice->fiber->deadline;
        if (end > 0 && (!*deadline || end < *deadline)) *deadline = end;
        return false;
    }
    hilen_stack_drop(choice->fiber->stack);
    dispose(choice->fiber);
    choice->fiber = nullptr;
    check(pthread_mutex_lock(&lock));
    job->done = true;
    notify_locked();
    check(pthread_mutex_unlock(&lock));
    return true;
}

static void cancel_pending(HChoice *choices, int64_t count) {
    for (int64_t i = 0; i < count; i++) {
        if (choices[i].fiber) hilen_task_cancel(choices[i].id);
    }
    for (;;) {
        uint64_t observed = selection_signal;
        double deadline = 0;
        bool pending = false;
        for (int64_t i = 0; i < count; i++) {
            if (choices[i].fiber && !poll_job(&choices[i], &deadline)) pending = true;
        }
        if (!pending) return;
        wait_selection(observed, deadline, false);
    }
}

static bool poll_choice(HChoice *choice, double start_time, double *deadline, bool *received) {
    switch (choice->kind) {
        case H_RECEIVE:
            return hilen_select_receive(choice->id, choice->output, received);
        case H_SEND:
            *received = hilen_send(choice->id, choice->input);
            return true;
        case H_TIMER: {
            double end = start_time + choice->seconds;
            if (end > hilen_clock()) {
                if (!*deadline || end < *deadline) *deadline = end;
                return false;
            }
            *received = true;
            return true;
        }
        case H_WAIT:
            if (!poll_job(choice, deadline)) return false;
            Job *job = (Job *)(intptr_t)choice->id;
            *received = !job->cancel && hilen_task_finish(choice->id, choice->output, false);
            return true;
    }
    return false;
}

HILEN_CALL int64_t hilen_select(HChoice *choices, int64_t count, _Atomic uint64_t *turn, bool *received) {
    double start_time = hilen_clock();
    uint64_t ticket = atomic_fetch_add(turn, 1);
    int64_t first_arm = (int64_t)(ticket % (uint64_t)count);
    int64_t winner = -1;
    selectors++;
    while (!hilen_task_cancelled()) {
        uint64_t observed = selection_signal;
        double deadline = 0;
        int64_t i = first_arm;
        do {
            if (poll_choice(&choices[i], start_time, &deadline, received)) {
                winner = i;
                break;
            }
            i = i + 1 == count ? 0 : i + 1;
        } while (i != first_arm);
        if (winner >= 0) {
            if (winner != first_arm) {
                uint64_t next = ticket + 1;
                uint64_t skipped = (uint64_t)((winner - first_arm + count) % count);
                atomic_compare_exchange_strong(turn, &next, ticket + 1 + skipped);
            }
            break;
        }
        wait_selection(observed, deadline, true);
    }
    cancel_pending(choices, count);
    selectors--;
    return winner;
}
