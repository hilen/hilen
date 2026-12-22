#ifndef HILEN_STACK_H
#define HILEN_STACK_H

typedef struct HilenStack HilenStack;

// A stack runs on 1 thread only, the one that first enters it.
HilenStack *hilen_stack_new(void (*entry)());
// Runs the stack until it leaves or its entry returns.
void hilen_stack_enter(HilenStack *stack);
void hilen_stack_leave();
void hilen_stack_drop(HilenStack *stack);

// Too deep recursion on this thread ends the program with an error, until it
// is no longer watched. The first thread of a program is watched from its start.
void hilen_stack_watch();
void hilen_stack_unwatch();

#endif
