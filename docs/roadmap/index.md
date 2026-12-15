# Roadmap

- [Project C files](c-build.md) Compile C sources and search project library folders.
- [Native graphics](gpu.md#the-flat-wrapper) Call Dawn through a C wrapper.
- [WebAssembly](webassembly.md) Build Math programs and the standard library for browsers.
- [Browser graphics](gpu.md#in-the-browser) Implement the same wrapper in TypeScript over WebGPU.
- [Windows, iOS and Android](platforms.md) Compile, link and package apps for each target.
- [Portable libraries](portable-libraries.md) Use one `.mathlib` across targets.
- [`import C`](import-c.md) Support structs, callbacks and raw pointers.
- [Operators](operators.md) Add `-=`, `*=`, `/=`, `%=` and `--`.
- [Weak arguments](weak-arguments.md) Keep temporary heaps alive through the call.
- [Linker cache](linker-cache.md) Keep the cached command usable after a library search fails.
- [Performance](performance.md) Profile the benchmark where Math trails most.
- [Array safety](array-safety.md) Prove memory safety for every valid sequence of calls.
- [Element access](element-access.md) Read elements without implicit copies.
- [Branch results](branch-moves.md) Move values out of `if` and `match` branches.
- [List loops](loop-moves.md) Let a loop take ownership of list elements.
