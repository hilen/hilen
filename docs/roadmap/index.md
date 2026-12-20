# Roadmap

## Highest priority

[Portable libraries](portable-libraries.md) come first. The next task is
to make the shared `db` code and SQLite work from compiled packages alone.
Verify that data survives closing and reopening the app, then test PostgreSQL
against a real server.

- [Native dependencies](portable-libraries.md#native-dependencies) Track each library and its tests.
- [Portable debugging](portable-libraries.md#debugging) Check stack traces, source mapping and unused code on each target.
- [Stable ABI](portable-libraries.md#stable-abi) Link libraries built by different Hilen compiler versions.
- [Package registry](registry.md) Preserve signed releases and lock files across compatible builds.

## Other roadmap items

- [Project C files](c-build.md) Compile C sources and search project library folders.
- [Native graphics](gpu.md#the-flat-wrapper) Use wgpu-native through a C wrapper on macOS.
- [Browser builds](webassembly.md) Add C imports, the web client and packages to programs in a browser.
- [Browser graphics](gpu.md#in-the-browser) Implement the same wrapper in TypeScript over WebGPU.
- [Windows, iOS and Android](platforms.md) Verify physical devices, signing and platform services.
- [`import C`](import-c.md) Support structs, callbacks and raw pointers.
- [Performance](performance.md) Profile the benchmark where Hilen trails most.
- [Array safety](array-safety.md) Prove memory safety for every valid sequence of calls.
- [macOS linking](../../compiler/macho.hl) Use the generated symbol list in the standalone linker. Fall back to the system list if an object cannot be read.
