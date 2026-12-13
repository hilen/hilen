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
  Dawn is not a library of the system.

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
