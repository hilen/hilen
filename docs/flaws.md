# Flaws

Each section names a flaw in the design of Hilen or its compiler and gives
the proof. The programs build with the installed `hl`. The times are from an
Apple M1 Pro under Linux.

## A `drop` or `text` method can free what is still in use

[`heap_loans.hl`](../compiler/heap_loans.hl) refuses a change of a heap
while a part of it is still read, like a slice or the array that `map` runs
over. It follows the calls that stand in the source. A `drop` method runs with
no call in the source, and so does a `text` method behind `print`. So the rule
does not see a change inside of them.

```hilen
Bag {
    items: [Text]
}

Eraser {
    bag: Weak<Bag>
}

Eraser {
    drop {
        bag.items = []
    }
}

clear(w: Weak<Bag>) {
    eraser = Eraser { bag: w }
    print("cleared")
}

note(w: Weak<Bag>, item: Text) -> Text {
    clear(w)
    item + "!"
}

main {
    h = Heap.new(Bag { items: ["one {1}" "two {2}"] })
    w = h.weak
    print(h.items.map(note(w, a)))
}
```

`hl run -fsanitize=address -g main.hl` stops with a use after free. The
paths are cut to the file name:

```text
ERROR: AddressSanitizer: heap-use-after-free
READ of size 5 thread T0
    #2 in h_join values.h:162
    #3 in note main.hl:22
    #4 in hilen_main main.hl:28
```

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
[`books.hl`](../driver/books.hl). So the editor and the compiler can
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

## `std` has 2 kinds of text and array

The C of a program uses `HText` and `HArray` of
[`values.h`](../std/values.h). The C files of `std`, like
[`text.c`](../std/text.c) and [`file.c`](../std/file.c), use `Text` and
`Array`. The compiler turns one into the other at each call, with functions
like `h_view` and `h_import_text`. So each value from `std` is made a second
time, and a fix in one kind does not reach the other.

## `std` modules are found by scanning names

[`reader_uses`](../driver/readers.hl#L41) checks every name in the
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

The compiler reads and checks `std/time.hl` for this program. The C has no
trace of it, because code that nothing uses is left out.

## A build reports only 1 error

[`check_unit`](../compiler/bodies.hl#L645) returns at the first error in the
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
[`editor_problem`](../driver/editor.hl#L100).
[`notify`](../driver/workspace.hl#L181) also needs the path to start
with `/`. A Windows path like `C:\app\main.hl` has 1 more `:` and no leading
`/`. So the server would put the error on line 1 of the file open in the
editor, not at the place the error names. This part comes from reading the
code. It was not run on Windows.

## The language server checks the whole project on every request

[`editor_program`](../driver/workspace.hl#L171) runs a full
`check_entry` of the project. The server calls it when a file opens or
changes, and for every hover, definition, completion, references and rename.
[`serve_editor`](../driver/protocol.hl#L135) handles 1 request at a
time, so the next request waits.

`hl explicit driver/main.hl` runs the same check of the `driver`
project, 33,555 lines with the compiler. It took 2.5 s.

## Completion falls back to a second type guesser

When the check fails, [`editor_query`](../driver/symbols.hl#L319)
answers completion with `index_source`. That code in
[`index_values.hl`](../driver/index_values.hl) reads types out of text,
like splitting `"A -> B"` on ` -> `. So while the project has an error,
completion comes from a second type system that the compiler does not use.

## A program becomes 1 C file

The self-host build writes the compiler and the driver into one C file.
The C compiler cannot build parts of it in parallel or skip unchanged
parts. Compare `hl -O0 driver <empty folder>` with `hl c driver` to
separate the native build from checking and generating C.

## The compiler keeps its own data in untyped records

- A syntax node is a kind and a list of numbers, in
  [`SyntaxNode`](../compiler/syntax.hl#L82). A checked expression is the
  same, in [`ProgramExpr`](../compiler/program.hl#L72).
- A type is 1 flat [`ProgramType`](../compiler/program.hl#L18) record where
  unused fields hold `-1`.
- The kind of a type is a text compare like `family == "Option"`, in 208
  places.
- `Resolver` is spread over 47 files and `CEmitter` over 35.

Hilen has enums with payloads, but the compiler does not use them for its
own nodes. So nothing catches a pass that forgets a case. That is what lets
the code table of built-in methods keep growing.
