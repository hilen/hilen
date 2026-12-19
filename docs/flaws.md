# Flaws

Each section names a flaw in the design of Hilen or its compiler and gives
the proof. The programs build with the installed `hl`. The times are from an
Apple M1 Pro under Linux.

## A closure can carry a `Weak` to another thread

A function type does not record what its closure captures. So
[`thread_safe`](../compiler/async.hl#L8) cannot see a `Weak` inside a
closure. It does refuse a `Weak` or a `Heap` in an array, a dictionary, a
struct field, an `Option` or an enum case. The counts of
[`HHeap`](../compiler/emit_runtime.hl#L35) are plain `size_t`. So 2 threads
that copy or drop a `Weak` to the same heap lose updates of its count. A
lost update frees the heap while it is still in use, or never frees it.

This program has no `import C`:

```hilen
Node {
    value: I64
}

worker(inbox: Channel<I64 -> I64>) -> I64 {
    total = 0
    inbox.receive.join {
        Some(f) {
            for i = 0..200000 {
                total += f(1)
                again = f.clone()
                total += again(0)
            }
        }
        None {}
    }
    total
}

main {
    owner = Heap.new(Node { value: 7 })
    link = owner.weak
    other = owner.weak
    reader: I64 -> I64 = if link.alive {
        a
    } else {
        0
    }
    inbox: Channel<I64 -> I64> = Channel.new
    job = Thread.spawn(inbox, worker)
    inbox.send(reader)
    count = 0
    for i = 0..200000 {
        copy = other.clone()
        if copy.alive {
            count++
        }
    }
    print(count)
    print(job.join)
}
```

A plain `hl run main.hl` aborted in 6 of 20 runs with:

```text
free(): double free detected in tcache 2
```

`hl run -fsanitize=address -g main.hl` found a use after free in 2 of 5
runs. The other 3 ended with a leak of 40 bytes. The addresses are cut and
the paths are cut to the file name:

```text
ERROR: AddressSanitizer: heap-use-after-free
READ of size 8 thread T1
    #0 in h_retain21 main.hl:509
    #1 in h_fn2_closure main.hl:25
freed by thread T0 here:
    #1 in h_drop21 main.hl:514
    #2 in h_fn1_main main.hl:38
```

The main thread frees the heap at the end of its loop on line 38, while
`owner` is still alive and the worker still holds the closure.
`hl run -fsanitize=thread -g main.hl` reported 26 data races. In each one
the main thread and the worker thread touch the heap with no lock. 25 are
on the `weak` count. 1 is the main thread freeing the heap after the worker
read it.

## The methods of built-in types live in the checker

The methods of arrays, sets, dictionaries, `Text` and `Option` are matched
by name in [`values.hl`](../compiler/values.hl#L1035) and
[`array_calls.hl`](../compiler/array_calls.hl#L5). Each one gets a negative
code like `ARRAY_MAP = -61`. 37 more places in `compiler/` test a bare
number, like `target == -17`. The checker,
[the lifetime pass](../compiler/lifetimes.hl#L319) and the C writer each
handle these codes by hand. So a new method needs an edit in all 3.

`std/array.hl`, `std/option.hl`, `std/result.hl`, `std/heap.hl`,
`std/text.hl` and `std/dictionary.hl` are read only by the editor, through
[`books.hl`](../standalone/books.hl). So the editor and the compiler can
disagree. `std/array.hl` declares `shrink_to_fit`:

```hilen
main {
    xs = [1 2 3]
    xs.reserve(100)
    xs.shrink_to_fit()
    print(xs.count)
}
```

```text
main.hl:4:8: an array has no method `shrink_to_fit`
```

## The compiler writes C in 3 ways with 2 runtimes

- [`emit_runtime.hl`](../compiler/emit_runtime.hl) holds a runtime as C
  text, with `HArray`, `HHeap`, `HText` and `HClosure`.
- `std/array.c` and `std/heap.c` hold a second runtime, with `Array` and
  `Heap`.
- [`standard_program`](../compiler/standard.hl#L41) is a third C writer. It
  and its 5 helper files `compiler/standard_*.hl` are 1,498 lines. It writes
  the C of a single-file program that passes its 11 checks of shape and the
  checks in its helpers. Any other program goes to the main writer.

The 2 heaps have different fields:

```c
typedef struct HHeap {
    void *data;
    size_t strong;
    size_t weak;
    size_t readers;
    bool changing;
} HHeap;

typedef struct Heap {
    int64_t weak;
    bool live;
    bool moved;
    uint16_t busy;
    alignas(max_align_t) unsigned char value[];
} Heap;
```

A fix in one runtime does not reach the other. The race of the first section
is in the count of `HHeap`.

## `std` modules are found by scanning names

[`reader_uses`](../standalone/readers.hl#L41) checks every name in the
program against lists written by hand. A name like `now`, `time`, `glob` or
`cli` pulls in a std file, also when it is the user's own variable. Each
export list is written twice, once in `reader_uses` and once in
`add_readers` below it.

```hilen
main {
    time = 5
    print(time)
}
```

`hl c main.hl | wc -l` gives 1,510 lines. The C holds 10 methods of `Time`
from `std/time.hl`, like `year`, `month` and `weekday`. With `x` in place of
`time` it gives 392 lines.

## A build reports only 1 error

[`check_unit`](../compiler/bodies.hl#L607) returns at the first error in the
whole project. This file has 3 errors:

```hilen
first -> I64 {
    "text"
}

second -> Bool {
    42
}

main {
    print(first)
    print(second)
    print(missing_name)
}
```

```text
main.hl:2:5: `first` must give a `I64`, but this is a `Text`
```

Each fix needs a new build to show the next error. In the editor, 1 error in
any file hides the errors of all other files.

## Errors are plain text

An error is a `Text` like `path:line:column: message`. The language server
gets the place back by splitting that text on `:` in
[`editor_problem`](../standalone/editor.hl#L100).
[`notify`](../standalone/workspace.hl#L197) also needs the path to start
with `/`. A Windows path like `C:\app\main.hl` has 1 more `:` and no leading
`/`. So the server would put the error on line 1 of the file open in the
editor, not at the place the error names. This part comes from reading the
code. It was not run on Windows.

## The language server checks the whole project on every request

[`editor_program`](../standalone/workspace.hl#L171) runs a full
`check_entry` of the project. The server calls it when a file opens or
changes, and for every hover, definition, completion, references and rename.
[`serve_editor`](../standalone/protocol.hl#L135) handles 1 request at a
time, so the next request waits.

`hl explicit standalone/main.hl` runs the same check of the `standalone`
project, 33,555 lines with the compiler. It took 2.5 s.

## Completion falls back to a second type guesser

When the check fails, [`editor_query`](../standalone/symbols.hl#L319)
answers completion with `index_source`. That code in
[`index_values.hl`](../standalone/index_values.hl) reads types out of text,
like splitting `"A -> B"` on ` -> `. So while the project has an error,
completion comes from a second type system that the compiler does not use.

## A program becomes 1 C file

The 33,555 lines of the compiler and the driver become 1 C file of 292,874
lines. The C compiler cannot build parts of it in parallel or skip parts
that did not change. `hl -O0 standalone <empty folder>` took 17.2 s.
`hl c standalone`, which only checks and writes the C, took 3.2 s.

## The compiler keeps its own data in untyped records

- A syntax node is a kind and a list of numbers, in
  [`SyntaxNode`](../compiler/syntax.hl#L82). A checked expression is the
  same, in [`ProgramExpr`](../compiler/program.hl#L72).
- A type is 1 flat [`ProgramType`](../compiler/program.hl#L18) record where
  unused fields hold `-1`.
- The kind of a type is a text compare like `family == "Option"`, in 144
  places.
- `Resolver` is spread over 44 files and `CEmitter` over 37.

Hilen has enums with payloads, but the compiler does not use them for its
own nodes. So nothing catches a pass that forgets a case. That is what lets
the code table of built-in methods and the 3 C writers keep growing.
