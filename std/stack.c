#define _DARWIN_C_SOURCE
#define _XOPEN_SOURCE 700
#define _DEFAULT_SOURCE

#include <stdlib.h>
#include <sys/mman.h>
#if !defined(__aarch64__) && !defined(__x86_64__)
#include <ucontext.h>
#endif
#include <unistd.h>

#include "memory.h"
#include "stack.h"

// Save the registers preserved by a normal C call. A fresh stack enters
// through the third argument. A resumed stack returns to the caller.
#if defined(__aarch64__) || defined(__x86_64__)
typedef void *Stack;

#if defined(__aarch64__)
#define SWITCH_STACK \
    "stp x29, x30, [sp, #-176]!\n" \
    "stp x19, x20, [sp, #16]\n" \
    "stp x21, x22, [sp, #32]\n" \
    "stp x23, x24, [sp, #48]\n" \
    "stp x25, x26, [sp, #64]\n" \
    "stp x27, x28, [sp, #80]\n" \
    "stp d8, d9, [sp, #96]\n" \
    "stp d10, d11, [sp, #112]\n" \
    "stp d12, d13, [sp, #128]\n" \
    "stp d14, d15, [sp, #144]\n" \
    "mrs x9, fpcr\n" \
    "str x9, [sp, #160]\n" \
    "mov x9, sp\n" \
    "str x9, [x0]\n" \
    "mov sp, x1\n" \
    "cbz x2, 1f\n" \
    "blr x2\n" \
    "brk #0\n" \
    "1: ldr x9, [sp, #160]\n" \
    "msr fpcr, x9\n" \
    "ldp d14, d15, [sp, #144]\n" \
    "ldp d12, d13, [sp, #128]\n" \
    "ldp d10, d11, [sp, #112]\n" \
    "ldp d8, d9, [sp, #96]\n" \
    "ldp x27, x28, [sp, #80]\n" \
    "ldp x25, x26, [sp, #64]\n" \
    "ldp x23, x24, [sp, #48]\n" \
    "ldp x21, x22, [sp, #32]\n" \
    "ldp x19, x20, [sp, #16]\n" \
    "ldp x29, x30, [sp], #176\n" \
    "ret\n"
#else
#define SWITCH_STACK \
    "pushq %rbp\n" \
    "pushq %rbx\n" \
    "pushq %r12\n" \
    "pushq %r13\n" \
    "pushq %r14\n" \
    "pushq %r15\n" \
    "subq $8, %rsp\n" \
    "stmxcsr (%rsp)\n" \
    "fnstcw 4(%rsp)\n" \
    "movq %rsp, (%rdi)\n" \
    "movq %rsi, %rsp\n" \
    "testq %rdx, %rdx\n" \
    "jz 1f\n" \
    "callq *%rdx\n" \
    "ud2\n" \
    "1: ldmxcsr (%rsp)\n" \
    "fldcw 4(%rsp)\n" \
    "addq $8, %rsp\n" \
    "popq %r15\n" \
    "popq %r14\n" \
    "popq %r13\n" \
    "popq %r12\n" \
    "popq %rbx\n" \
    "popq %rbp\n" \
    "retq\n"
#endif

#if defined(__aarch64__) && !defined(__clang__)
// GCC ignores `naked` on Arm64, so the switch is assembly outside a C function.
void hilen_switch_stack(Stack *save, Stack next, void (*entry)());
__asm__(".text\n"
        ".p2align 2\n"
        ".globl hilen_switch_stack\n"
        ".hidden hilen_switch_stack\n"
        ".type hilen_switch_stack, %function\n"
        "hilen_switch_stack:\n" SWITCH_STACK
        ".size hilen_switch_stack, .-hilen_switch_stack\n");
#else
__attribute__((naked)) static void hilen_switch_stack(Stack *save, Stack next, void (*entry)()) {
    __asm__ volatile(SWITCH_STACK);
}
#endif
#else
typedef ucontext_t Stack;
#endif

#define STACK_SIZE (512 * 1024)

struct HilenStack {
    Stack context;
    Stack caller;
    void *memory;
    void (*entry)();
    bool started;
};

static thread_local HilenStack *running = nullptr;

static void begin() {
    running->entry();
    hilen_stack_leave();
}

HilenStack *hilen_stack_new(void (*entry)()) {
    HilenStack *stack = calloc(1, sizeof *stack);
    if (!stack) {
        hilen_stop("out of memory");
    }
    size_t guard = sysconf(_SC_PAGESIZE);
    stack->memory = mmap(nullptr, STACK_SIZE, PROT_READ | PROT_WRITE,
                         MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (stack->memory == MAP_FAILED || mprotect(stack->memory, guard, PROT_NONE)) {
        hilen_stop("cannot allocate a task stack");
    }
    stack->entry = entry;
#if defined(__aarch64__) || defined(__x86_64__)
    stack->context = (char *)stack->memory + STACK_SIZE;
#else
    if (getcontext(&stack->context)) {
        hilen_stop("task operation failed");
    }
    stack->context.uc_stack.ss_size = STACK_SIZE - guard;
    stack->context.uc_stack.ss_sp = (char *)stack->memory + guard;
    stack->context.uc_stack.ss_flags = 0;
    stack->context.uc_link = nullptr;
    makecontext(&stack->context, begin, 0);
#endif
    return stack;
}

void hilen_stack_enter(HilenStack *stack) {
    HilenStack *parent = running;
    running = stack;
#if defined(__aarch64__) || defined(__x86_64__)
    void (*first)() = stack->started ? nullptr : begin;
    stack->started = true;
    hilen_switch_stack(&stack->caller, stack->context, first);
#else
    if (swapcontext(&stack->caller, &stack->context)) {
        hilen_stop("task operation failed");
    }
#endif
    running = parent;
}

void hilen_stack_leave() {
#if defined(__aarch64__) || defined(__x86_64__)
    hilen_switch_stack(&running->context, running->caller, nullptr);
#else
    if (swapcontext(&running->context, &running->caller)) {
        hilen_stop("task operation failed");
    }
#endif
}

void hilen_stack_drop(HilenStack *stack) {
    if (munmap(stack->memory, STACK_SIZE)) {
        hilen_stop("task operation failed");
    }
    free(stack);
}
