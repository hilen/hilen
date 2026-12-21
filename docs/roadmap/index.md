# Roadmap

## Highest priority

The next [portable library](portable-libraries.md) task is
[browser graphics](graphics.md). Start by linking a compiled `window`
package in a browser. Open a canvas, deliver a pointer event to Hilen
and close it. Then add WebGPU drawing and the view tests.

- [Graphics checks](graphics.md#what-runs) See what ran on macOS and Linux and what remains on each platform.
- [Native dependencies](portable-libraries.md#native-dependencies) Track each library and its tests.
- [Portable debugging](portable-libraries.md#debugging) Check stack traces, source mapping and unused code on each target.
- [Stable ABI](portable-libraries.md#stable-abi) Link libraries built by different Hilen compiler versions.
- [Package registry](registry.md) Preserve signed releases and lock files across compatible builds.

## Other roadmap items

- [Project C files](c-build.md) Compile C sources and search project library folders.
- [Native graphics](graphics.md#desktop-and-device-work-still-open) Verify physical displays, Wayland and device services.
- [Browser builds](webassembly.md) Add C imports, the web client and packages to programs in a browser.
- [Rendering design](gpu.md) Keep the native and browser implementations on the same interface.
- [Windows, iOS and Android](platforms.md) Verify physical devices, signing and platform services.
- [`import C`](import-c.md) Support structs, callbacks and raw pointers.
- [Performance](performance.md) Profile the benchmark where Hilen trails most.
- [Array safety](array-safety.md) Prove memory safety for every valid sequence of calls.
- [macOS linking](../../compiler/macho.hl) Use the generated symbol list in the standalone linker. Fall back to the system list if an object cannot be read.
