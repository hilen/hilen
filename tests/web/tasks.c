#include <stdatomic.h>
#include <stdio.h>
#include <string.h>

#include "file.h"
#include "hilen_net.h"
#include "memory.h"
#include "process.h"
#include "system.h"
#include "thread.h"
#include "time.h"

#define TASKS 40

typedef struct Triple {
    int64_t a, b, c;
} Triple;

static const hilen_type number = { .size = sizeof(int64_t) };
static _Atomic(Triple) triple;
static _Atomic(unsigned __int128) wide = 0;
static int64_t box = 0;
static int64_t numbers = 0;

static void expect(bool good, const char *what) {
    if (!good) {
        hilen_stop(what);
    }
}

// The values on the stack have to survive every wait of the task.
static void slow_square(void *work, void *output) {
    int64_t n = *(int64_t *)work;
    volatile int64_t kept[64] = {};
    for (int i = 0; i < 64; i++) {
        kept[i] = n * 1000 + i;
    }
    for (int round = 0; round < 3; round++) {
        hilen_sleep((double)(n % 5 + 1) / 1000);
        for (int i = 0; i < 64; i++) {
            expect(kept[i] == n * 1000 + i, "a task lost its stack");
        }
    }
    *(int64_t *)output = n * n;
}

// This task has no stack of its own at its first wait, so nothing but the
// wait itself puts the pointer to the stack back.
static void bare(void *work, void *output) {
    hilen_task_pause(0.001, true);
    slow_square(work, output);
}

static void nested(void *work, void *output) {
    int64_t inner = hilen_task_new(HILEN_SCOPED, &number, work, &number, slow_square);
    hilen_task_wait(inner, output, true);
    hilen_task_drop(inner);
}

static void receiver(void *work, void *output) {
    int64_t sum = 0;
    int64_t value = 0;
    while (hilen_receive(numbers, &value, true)) {
        sum += value;
    }
    *(int64_t *)output = sum;
}

static void sleeper(void *work, void *output) {
    hilen_sleep(60);
    *(int64_t *)output = 0;
}

static void count_up(void *input, void *work, void *result) {
    for (int i = 0; i < 20000; i++) {
        (*(int64_t *)hilen_lock(box))++;
        hilen_unlock(box);
        atomic_fetch_add(&wide, (unsigned __int128)1 << 64);
        Triple old = atomic_load(&triple);
        while (!atomic_compare_exchange_strong(&triple, &old, ((Triple){old.a + 1, old.b + 2, old.c + 3}))) {
        }
    }
    hilen_sleep(0.002);
    *(int64_t *)result = *(int64_t *)input * 2;
}

static void check_tasks() {
    const hilen_task_fn kinds[] = { slow_square, nested, bare };
    int64_t ids[TASKS] = {};
    for (int64_t i = 0; i < TASKS; i++) {
        ids[i] = hilen_task_new(HILEN_SCOPED, &number, &i, &number, kinds[i % 3]);
    }
    for (int64_t i = 0; i < TASKS; i++) {
        int64_t square = 0;
        hilen_task_wait(ids[i], &square, false);
        hilen_task_drop(ids[i]);
        expect(square == i * i, "a task gave a wrong result");
    }
    printf("tasks\n");
}

static void check_channel() {
    numbers = hilen_channel(&number);
    int64_t none = 0;
    int64_t id = hilen_task_new(HILEN_SCOPED, &number, &none, &number, receiver);
    for (int64_t i = 1; i <= 100; i++) {
        hilen_send(numbers, &i);
        if (i % 25 == 0) {
            hilen_sleep(0.002);
        }
    }
    hilen_close(numbers);
    int64_t sum = 0;
    hilen_task_wait(id, &sum, false);
    hilen_task_drop(id);
    hilen_shared_drop(numbers);
    expect(sum == 5050, "a channel lost a message");
    printf("channel\n");
}

static void check_cancel() {
    int64_t none = 0;
    double start = hilen_clock();
    int64_t id = hilen_task_new(HILEN_SCOPED, &number, &none, &number, sleeper);
    expect(!hilen_task_wait_for(id, 0.02), "a wait with a limit did not end");
    hilen_task_drop(id);
    expect(hilen_clock() - start < 5, "a cancelled task went on");
    printf("cancel\n");
}

static void check_threads() {
    int64_t zero = 0;
    box = hilen_mutex(&number, &zero);
    int64_t ids[4] = {};
    for (int64_t i = 0; i < 4; i++) {
        ids[i] = hilen_spawn(&number, &i, &number, &zero, &number, count_up);
    }
    for (int64_t i = 0; i < 4; i++) {
        int64_t result = 0;
        hilen_join(ids[i], &result);
        hilen_shared_drop(ids[i]);
        expect(result == i * 2, "a thread gave a wrong result");
    }
    int64_t total = 0;
    hilen_mutex_load(box, &total);
    hilen_shared_drop(box);
    expect(total == 80000, "a lock let 2 threads in");
    Triple sum = atomic_load(&triple);
    expect(sum.a == 80000 && sum.b == 160000 && sum.c == 240000, "an atomic struct lost a write");
    expect(atomic_load(&wide) == (unsigned __int128)80000 << 64, "a wide atomic lost a write");
    printf("threads\n");
}

static TextView view(const char *text) {
    return (TextView){ text, (int64_t)strlen(text) };
}

static void expect_text(Text got, const char *wanted) {
    if (!Text_eq(got.view, view(wanted))) {
        hilen_stop(got.view.bytes);
    }
    Text_drop(got);
}

static void check_refusals() {
    expect_text(hilen_platform(), "web");
    expect_text(hilen_file_name(view("notes/day.txt")), "day.txt");
    expect(!hilen_file_exists(view("day.txt")), "a browser has a file");
    Result_Text text = hilen_read_file(view("day.txt"));
    expect(text.tag == RESULT_ERR, "a browser read a file");
    expect_text(text.as.Err.value_0, "cannot read day.txt: a browser has no files");
    Array none = {};
    Result_Captured run = Captured_execute(view("ls"), &none, view(""), &none, true);
    expect(run.tag == RESULT_ERR, "a browser ran a program");
    expect_text(run.as.Err.value_0, "cannot run ls: a browser cannot start programs");
    expect(!tcp_open("127.0.0.1", 80, false), "a browser opened a socket");
    expect_text(hilen_tcp_error(), "a browser has no sockets");
    printf("refusals\n");
}

int main() {
    check_tasks();
    check_channel();
    check_cancel();
    check_threads();
    check_refusals();
    expect(hilen_live == 0, "something stays in memory");
    printf("done\n");
}
