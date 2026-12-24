#include <stdint.h>
#include <stdlib.h>

#include "memory.h"
#include "stack.h"

#define STACK_SIZE (512 * 1024)
#define STACK_END 0x48494c454e535441u

struct HilenStack {
    void (*entry)();
    uint64_t *memory;
};

// Both calls wait in the page. The first one comes back when the stack
// leaves or ends, the second one when the stack is entered again.
__attribute__((import_module("hilen"), import_name("stack_enter"))) void hilen_host_enter(HilenStack *stack);
__attribute__((import_module("hilen"), import_name("stack_leave"))) void hilen_host_leave(HilenStack *stack);

static thread_local HilenStack *running = nullptr;

// WebAssembly keeps the stack of C in its memory, and the page knows
// nothing of the pointer to it.
static inline void *stack_pointer() {
    void *pointer = nullptr;
    __asm__ volatile(".globaltype __stack_pointer, i32\n"
                     "global.get __stack_pointer\n"
                     "local.set %0" : "=r"(pointer));
    return pointer;
}

static inline void move_stack_pointer(void *pointer) {
    __asm__ volatile(".globaltype __stack_pointer, i32\n"
                     "local.get %0\n"
                     "global.set __stack_pointer" :: "r"(pointer));
}

__attribute__((export_name("hilen_stack_start"))) void hilen_stack_start(HilenStack *stack) {
    move_stack_pointer((char *)stack->memory + STACK_SIZE);
    stack->entry();
}

HilenStack *hilen_stack_new(void (*entry)()) {
    HilenStack *stack = malloc(sizeof *stack);
    uint64_t *memory = aligned_alloc(16, STACK_SIZE);
    if (!stack || !memory) {
        hilen_stop("cannot allocate a task stack");
    }
    *memory = STACK_END;
    *stack = (HilenStack){ .entry = entry, .memory = memory };
    return stack;
}

void hilen_stack_enter(HilenStack *stack) {
    void *pointer = stack_pointer();
    HilenStack *parent = running;
    running = stack;
    hilen_host_enter(stack);
    running = parent;
    move_stack_pointer(pointer);
    if (*stack->memory != STACK_END) {
        hilen_stop("a task used more than its stack");
    }
}

void hilen_stack_leave() {
    void *pointer = stack_pointer();
    hilen_host_leave(running);
    move_stack_pointer(pointer);
}

void hilen_stack_drop(HilenStack *stack) {
    free(stack->memory);
    free(stack);
}
