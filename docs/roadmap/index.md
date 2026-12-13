# Roadmap

Open work on Math. Each entry says what is there now, what is needed and what
it blocks. An entry with more behind it has its own doc in this folder. Done
work leaves this file, git keeps its history.

An entry needs only the entries above it.

## C files and library folders in a project

- Now: `import C "sqlite3"` links the library as `-lsqlite3`, so the linker
  finds it only in the folders of the system. A project cannot name C files of
  its own. The only C file a build compiles is `src/runtime.c` of the
  compiler.
- Needed: the project file names C files, which the build compiles with `cc`
  and links into the program, and folders that hold the C libraries it links.
- Blocks: the [GPU library](gpu.md) on native. Its wrapper is a C file, and
  Dawn is not a library of the system. Also pidigits in
  [the benchmarks](../../benchmarks/README.md), GMP is in `/opt/homebrew/lib`
  on kotik.

## The GPU library on native

- Now: there is none.
- Needed: a Math library over a flat C wrapper of `webgpu.h`, with Dawn under
  it. [gpu.md](gpu.md) holds the choice and the reasons.
- Blocks: drawing with the GPU from Math.

## A WebAssembly backend

- Now: code generation goes through Cranelift. Cranelift writes machine code
  for x64, aarch64, riscv64 and s390x, and the Pulley bytecode of Wasmtime. It
  writes no WebAssembly, so no Math program runs in a browser.
- Needed: a code generator that writes WebAssembly. A function of an
  `import C` block becomes an import of the module, which the host page gives.
- Blocks: every browser target, the GPU library in the browser among them.

## The GPU library in the browser

- Now: there is none.
- Needed: the flat functions of the C wrapper written again in TypeScript over
  `navigator.gpu`, as the imports of the WebAssembly module. See
  [the browser part of gpu.md](gpu.md#in-the-browser).
- Blocks: Math programs that draw with the GPU in a browser.

## Builds for Windows, iOS and Android

- Now: the compiler takes its target from `cranelift_native`, so it builds
  programs only for the machine it runs on. Windows is not checked.
- Needed: a target for each of Windows, iOS and Android, with the link step and
  the app package each one needs. Cranelift already writes x64 and aarch64, the
  CPUs of these systems.
- Blocks: the GPU library on phones and on Windows.

## Portable library files

- Now: a library file holds machine code for the machine that built it, in
  the object format of its system, and names no target. A file from another
  system fails only in the link.
- Needed: code with no target in the file, which the compiler of a program
  turns into machine code on its own machine and keeps.
  [portable-libraries.md](portable-libraries.md) holds the research and the
  forms that code can take.
- Blocks: 1 library file for programs on every system.

## C structs, callbacks and pointers in `import C`

- Now: a function of an `import C` block takes and gives only numbers, `Bool`,
  texts and handles, the `CKind` of `src/typed.rs`. A Math struct lies in
  memory the way C lays it out, see `src/layout.rs`, but no call gives one to
  C.
- Needed: structs passed to C by address, and by value as the C rules of each
  platform say, C callbacks into Math code, and pointers to raw memory, like
  the bytes of a `[U8]`.
- Blocks: a direct binding of C libraries that use these, like `webgpu.h`. The
  GPU library does not wait for it, it goes through a flat wrapper, see
  [gpu.md](gpu.md#how-math-reaches-webgpuh).

## The signs `-=`, `*=`, `/=`, `%=` and `--`

- Now: Math has `+=` and `++` only, see the tokens of `src/lexer.rs`. `x -= y`
  does not parse, so code writes `x = x - y`.
- Needed: `-=`, `*=`, `/=`, `%=` and `--`, the way `+=` and `++` work.
- Blocks: nothing, the benchmarks write the long form.

## A new heap given straight to a `Weak` parameter

- Now: in `check(tree(depth))`, where `tree` gives a `Heap<Node>` and `check`
  takes a `Weak<Node>`, the heap is freed before `check` reads it. The
  program stops with `the Node of this Weak is gone`.
- Needed: the heap stays until the call returns.
- Blocks: nothing, `benchmarks/binarytrees` keeps each tree in a local first.

## A kept linker line turned off by a link that needs `LIBRARY_PATH`

- Now: `import C "gmp"` with `LIBRARY_PATH=/opt/homebrew/lib` on kotik makes
  the kept line of the linker fail, and `cc` then links. math tells
  `the linker fails with the line cc starts it with` and writes
  `"works":false` into `linker/line.json` of its cache, see `src/link.rs`.
  From then on every link goes through `cc`, until that file is deleted.
- Needed: a link that fails only for a reason outside the kept line does not
  turn the kept line off.
- Blocks: nothing.

## The speed of Math code

- Now: on the 5 tests of [the benchmarks](../../benchmarks/README.md), Math is
  7 to 16 times slower than the fastest of C, C++, Rust, Swift and Go. Where
  the time goes is not profiled.
- Needed: a profile of nbody, the slowest test, and the fix it points to.
- Blocks: nothing.

## Built-ins that give an element with no copy

- Now: `get`, `first`, `last` and `find` give a copy of the element, see
  `optional` in `src/codegen/heap.rs`. A program gets a copy it wrote no
  `clone()` for.
- Needed: they read the element where it stays, like `xs[0]`, so a name
  that keeps it writes `clone()` or moves it out.
- Blocks: nothing.

## A value that moves out of the branches of an `if` or a match

- Now: in `zs = if c { xs } else { ys }` each branch gives a copy of its
  local, because `taken` in `src/check/heap.rs` does not reach into the
  branches.
- Needed: a local at the end of a branch moves out, like a local behind a
  `=`.
- Blocks: nothing.

## A loop that takes the elements of its list

- Now: `for x in xs` reads each element where it is, so a body that keeps
  `x` writes `x.clone()`.
- Needed: a loop whose body moves `x` takes the list, like `for x in xs` in
  Rust, and `xs` has no value after it.
- Blocks: nothing.
