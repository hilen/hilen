#include <windows.h>
#include <stdlib.h>
#include "memory.h"
#include "stack.h"

typedef struct HilenStack {
    void *fiber;
    void (*entry)(void);
} HilenStack;

static thread_local void *caller = nullptr;

static VOID WINAPI begin(void *context) {
    HilenStack *stack = context;
    stack->entry();
    hilen_stack_leave();
    hilen_stop("completed task resumed");
}

HilenStack *hilen_stack_new(void (*entry)(void)) {
    HilenStack *stack = calloc(1, sizeof *stack);
    if (!stack) hilen_stop("out of memory");
    stack->entry = entry;
    stack->fiber = CreateFiberEx(0, 512 * 1024, FIBER_FLAG_FLOAT_SWITCH, begin, stack);
    if (!stack->fiber) hilen_stop("cannot create a task fiber");
    return stack;
}

void hilen_stack_enter(HilenStack *stack) {
    if (!IsThreadAFiber() && !ConvertThreadToFiberEx(NULL, FIBER_FLAG_FLOAT_SWITCH))
        hilen_stop("cannot convert worker to fiber");
    void *previous = caller;
    caller = GetCurrentFiber();
    SwitchToFiber(stack->fiber);
    caller = previous;
}

void hilen_stack_leave(void) {
    SwitchToFiber(caller);
}

void hilen_stack_drop(HilenStack *stack) {
    DeleteFiber(stack->fiber);
    free(stack);
}
