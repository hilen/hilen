#define _DARWIN_C_SOURCE
#define _XOPEN_SOURCE 700
#define _DEFAULT_SOURCE

#include <errno.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/mman.h>
#if !defined(__aarch64__) && !defined(__x86_64__)
#include <ucontext.h>
#endif
#include <unistd.h>

#include "memory.h"
#include "print.h"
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

// Save the registers preserved by a normal C call. A fresh stack enters
// through the third argument. A resumed stack returns to the caller.
#if defined(__aarch64__) || defined(__x86_64__)
typedef void *Stack;

__attribute__((naked)) static void switch_stack(Stack *save, Stack next, void (*entry)()) {
#if defined(__aarch64__)
    __asm__ volatile(
        "stp x29, x30, [sp, #-176]!\n"
        "stp x19, x20, [sp, #16]\n"
        "stp x21, x22, [sp, #32]\n"
        "stp x23, x24, [sp, #48]\n"
        "stp x25, x26, [sp, #64]\n"
        "stp x27, x28, [sp, #80]\n"
        "stp d8, d9, [sp, #96]\n"
        "stp d10, d11, [sp, #112]\n"
        "stp d12, d13, [sp, #128]\n"
        "stp d14, d15, [sp, #144]\n"
        "mrs x9, fpcr\n"
        "str x9, [sp, #160]\n"
        "mov x9, sp\n"
        "str x9, [x0]\n"
        "mov sp, x1\n"
        "cbz x2, 1f\n"
        "blr x2\n"
        "brk #0\n"
        "1: ldr x9, [sp, #160]\n"
        "msr fpcr, x9\n"
        "ldp d14, d15, [sp, #144]\n"
        "ldp d12, d13, [sp, #128]\n"
        "ldp d10, d11, [sp, #112]\n"
        "ldp d8, d9, [sp, #96]\n"
        "ldp x27, x28, [sp, #80]\n"
        "ldp x25, x26, [sp, #64]\n"
        "ldp x23, x24, [sp, #48]\n"
        "ldp x21, x22, [sp, #32]\n"
        "ldp x19, x20, [sp, #16]\n"
        "ldp x29, x30, [sp], #176\n"
        "ret");
#else
    __asm__ volatile(
        "pushq %rbp\n"
        "pushq %rbx\n"
        "pushq %r12\n"
        "pushq %r13\n"
        "pushq %r14\n"
        "pushq %r15\n"
        "subq $8, %rsp\n"
        "stmxcsr (%rsp)\n"
        "fnstcw 4(%rsp)\n"
        "movq %rsp, (%rdi)\n"
        "movq %rsi, %rsp\n"
        "testq %rdx, %rdx\n"
        "jz 1f\n"
        "callq *%rdx\n"
        "ud2\n"
        "1: ldmxcsr (%rsp)\n"
        "fldcw 4(%rsp)\n"
        "addq $8, %rsp\n"
        "popq %r15\n"
        "popq %r14\n"
        "popq %r13\n"
        "popq %r12\n"
        "popq %rbx\n"
        "popq %rbp\n"
        "retq");
#endif
}
#else
typedef ucontext_t Stack;
#endif

#define STACK_SIZE (512 * 1024)

typedef struct Fiber {
    Job *job;
    Stack context;
    void *stack;
    void (*entry)();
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

// A suspended stack always returns to its original worker.
static thread_local Stack scheduler = {};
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

bool hilen_task_cancelled() {
    if (!current) {
        return false;
    }
    check(pthread_mutex_lock(&lock));
    bool stop = cancelled(current->job);
    check(pthread_mutex_unlock(&lock));
    return stop;
}

static void suspend() {
#if defined(__aarch64__) || defined(__x86_64__)
    switch_stack(&current->context, scheduler, nullptr);
#else
    check(swapcontext(&current->context, &scheduler));
#endif
}

bool hilen_task_pause(double seconds, bool interruptible) {
    if (!current) {
        return false;
    }
    current->deadline = hilen_clock() + seconds;
    current->interruptible = interruptible;
    suspend();
    return true;
}

bool hilen_task_running() {
    return current != nullptr;
}

void hilen_task_park(const _Atomic uint64_t *signal, uint64_t observed, bool interruptible) {
    current->deadline = 0;
    current->signal = signal;
    current->observed = observed;
    current->interruptible = interruptible;
    suspend();
    current->signal = nullptr;
}

void hilen_task_park_until(const _Atomic uint64_t *signal, double deadline) {
    current->deadline = deadline;
    current->signal = signal;
    current->observed = 0;
    current->interruptible = true;
    suspend();
    current->signal = nullptr;
}

void hilen_task_notify() {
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
    suspend();
}

static Fiber *start(Job *job) {
    Fiber *fiber = allocate(sizeof(Fiber));
    fiber->job = job;
    size_t guard = sysconf(_SC_PAGESIZE);
    fiber->stack = mmap(nullptr, STACK_SIZE, PROT_READ | PROT_WRITE,
                        MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (fiber->stack == MAP_FAILED || mprotect(fiber->stack, guard, PROT_NONE)) {
        hilen_stop("cannot allocate a task stack");
    }
#if defined(__aarch64__) || defined(__x86_64__)
    fiber->context = (char *)fiber->stack + STACK_SIZE;
    fiber->entry = enter;
#else
    check(getcontext(&fiber->context));
    fiber->context.uc_stack.ss_size = STACK_SIZE - guard;
    fiber->context.uc_stack.ss_sp = (char *)fiber->stack + guard;
    fiber->context.uc_stack.ss_flags = 0;
    fiber->context.uc_link = &scheduler;
    makecontext(&fiber->context, enter, 0);
#endif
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
#if defined(__aarch64__) || defined(__x86_64__)
        switch_stack(&scheduler, fiber->context, fiber->entry);
        fiber->entry = nullptr;
#else
        check(swapcontext(&scheduler, &fiber->context));
#endif
        current = nullptr;
        if (!fiber->finished) {
            fiber->next = parked;
            parked = fiber;
            check(pthread_mutex_lock(&lock));
            continue;
        }
        Job *job = fiber->job;
        check(munmap(fiber->stack, STACK_SIZE));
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
    long limit = sysconf(_SC_NPROCESSORS_ONLN);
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

int64_t hilen_task_new(hilen_task_mode mode, const hilen_type *type, const void *work,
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

void hilen_task_clone(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    job->handles++;
    check(pthread_mutex_unlock(&lock));
}

bool hilen_task_finished(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    bool done = job->done;
    check(pthread_mutex_unlock(&lock));
    return done;
}

void hilen_task_cancel(int64_t id) {
    Job *job = (Job *)(intptr_t)id;
    check(pthread_mutex_lock(&lock));
    if (!job->done) job->cancel = true;
    check(pthread_cond_broadcast(&ready));
    check(pthread_mutex_unlock(&lock));
}

bool hilen_task_wait_for(int64_t id, double seconds) {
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
            suspend();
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
            suspend();
            current->waiting = nullptr;
            check(pthread_mutex_lock(&lock));
        }
    }
}

void hilen_task_wait(int64_t id, void *output, bool interruptible) {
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
    if (done && output && job->cancel) hilen_stop("cancelled task has no result");
    if (done && output) {
        copy(job->output, output, job->result);
    }
}

void hilen_task_drop(int64_t id) {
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
