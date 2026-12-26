#define _GNU_SOURCE
#define _DARWIN_C_SOURCE

#include "stack.h"

#ifdef __APPLE__
#include <TargetConditionals.h>
#endif

// A phone reports its crashes by itself, Windows and the browser have no signals.
#if defined(__linux__) && !defined(__ANDROID__) || defined(__APPLE__) && TARGET_OS_OSX
#define HILEN_WATCHES_STACK
#endif

#ifdef HILEN_WATCHES_STACK
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/mman.h>
#include <sys/ucontext.h>
#include <unistd.h>

// The full stack has no room for the handler, so it runs on this one.
static constexpr size_t SPARE_SIZE = 128 * 1024;

static thread_local void *spare = nullptr;

static uintptr_t stack_pointer(const ucontext_t *context) {
#if defined(__APPLE__) && defined(__aarch64__)
    return context->uc_mcontext->__ss.__sp;
#elif defined(__APPLE__)
    return context->uc_mcontext->__ss.__rsp;
#elif defined(__aarch64__)
    return context->uc_mcontext.sp;
#elif defined(__x86_64__)
    return (uintptr_t)context->uc_mcontext.gregs[REG_RSP];
#else
    return 0;
#endif
}

static void broken_access(int code, siginfo_t *info, void *context) {
    uintptr_t top = stack_pointer(context);
    uintptr_t address = (uintptr_t)info->si_addr;
    // A call writes right below the stack pointer, and its values stand above it.
    if (top && address + 64 * 1024 >= top && address < top + 1024 * 1024) {
        static const char text[] = "error: the recursion is too deep, the stack is full\n";
        fflush(stdout);
        if (write(STDERR_FILENO, text, sizeof text - 1) < 0) _exit(2);
        _exit(1);
    }
    // Anything else ends the program as it would without this handler.
    signal(code, SIG_DFL);
    raise(code);
}

static void watch_signal(int code) {
    struct sigaction known = {};
    if (sigaction(code, nullptr, &known) || known.sa_handler != SIG_DFL) return;
    struct sigaction action = {.sa_sigaction = broken_access, .sa_flags = SA_SIGINFO | SA_ONSTACK};
    sigaction(code, &action, nullptr);
}

__attribute__((constructor)) static void watch_program() {
    watch_signal(SIGSEGV);
    watch_signal(SIGBUS);
}

void hilen_stack_watch() {
    stack_t known = {};
    if (sigaltstack(nullptr, &known) || !(known.ss_flags & SS_DISABLE)) return;
    void *memory = mmap(nullptr, SPARE_SIZE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (memory == MAP_FAILED) return;
    stack_t next = {.ss_sp = memory, .ss_size = SPARE_SIZE};
    if (sigaltstack(&next, nullptr)) {
        munmap(memory, SPARE_SIZE);
        return;
    }
    spare = memory;
}

void hilen_stack_unwatch() {
    if (!spare) return;
    stack_t none = {.ss_flags = SS_DISABLE};
    if (!sigaltstack(&none, nullptr)) munmap(spare, SPARE_SIZE);
    spare = nullptr;
}
#else
void hilen_stack_watch() {
}

void hilen_stack_unwatch() {
}
#endif
