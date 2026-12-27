# Roadmap

## Highest priority

### Ownership of native resource fields

Verify ownership when a match arm returns a native resource field from a
nested result or option. Check that the resource stays live through its
last use and is released once on success and early exit. Shopping's first
frame borrows its surface from an option while drawing. Verify that path
with the desktop app.

[Futures and tasks](platforms.md#threads) transfer a move-only result
once. Native tests cover awaiting and joining, repeat waits, select,
cancellation and cleanup of an unclaimed result.

### Portable graphics and libraries

The [portable graphics tests](graphics.md#5-verify-browser-support) run
in Chromium, Firefox and WebKit. Next, verify hardware WebGPU readback
and presentation, then run Safari on macOS and iOS. Keep physical devices
and permission prompts separate from automated browser tests.

- [Graphics checks](graphics.md#what-runs) See what ran on macOS and Linux and what remains on each platform.
- [Native dependencies](portable-libraries.md#native-dependencies) Track each library and its tests.
- [Portable debugging](portable-libraries.md#debugging) Check stack traces, source mapping and unused code on each target.
- [Stable ABI](portable-libraries.md#stable-abi) Link libraries built by different Hilen compiler versions.
- [Package registry](registry.md) Preserve signed releases and lock files across compatible builds.

## Other roadmap items

- [Verbatim Rust ports](verbatim.md) covers the porting rules, proposed language and library support, and verification impact.
- [Full stack apps](full-stack.md) Language, library and tool changes for an app with a client, a shared API and a server.

- [Project C files](c-build.md) Compile C sources and search project library folders.
- [Native graphics](graphics.md#desktop-and-device-work-still-open) Verify physical displays, Wayland and device services.
- [Browser builds](webassembly.md) Extend supported imports, the web client and storage.
- [Rendering design](gpu.md) Keep the native and browser implementations on the same interface.
- [Windows, iOS and Android](platforms.md) Verify physical devices, signing and platform services.
- [`import C`](import-c.md) Verify callback lifetimes, Wayland server bindings and Linux desktop libraries.
- [Performance](performance.md) Measure text lookups, byte output, array growth and compiler speed on unchanged programs.
- [Array safety](array-safety.md) Extend direct reads to nested containers and verify the whole driver, including native calls.
- [macOS linking](../../compiler/macho.hl) Use the generated symbol list in the standalone linker. Fall back to the system list if an object cannot be read.
