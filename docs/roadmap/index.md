# Roadmap

## Highest priority

### Ownership of native resource fields

Fix copying of native resources with a `drop` hook and no `clone` hook.
A match arm can return a field of an owning payload as a copied handle.
Waiting on a future can also copy its result. Dropping the payload or the
future releases the only owner, and the copy can then use the freed
resource. Shopping's first frame exercises both paths through
`Result<Option<WindowSurface>>`.

The compiler must move the field and clear it from the original owner,
retain ownership through a valid clone, or reject the expression. A borrow
must keep the owner alive through its last use. Add compiler tests for
field extraction through nested result and option matches and for awaiting
and joining futures, with and without a clone hook. Run a native regression
that uses the resource after the match or wait and verifies one release
across success and early returns.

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

- [Project C files](c-build.md) Compile C sources and search project library folders.
- [Native graphics](graphics.md#desktop-and-device-work-still-open) Verify physical displays, Wayland and device services.
- [Browser builds](webassembly.md) Extend supported imports, the web client and storage.
- [Rendering design](gpu.md) Keep the native and browser implementations on the same interface.
- [Windows, iOS and Android](platforms.md) Verify physical devices, signing and platform services.
- [`import C`](import-c.md) Verify callback lifetimes, Wayland server bindings and Linux desktop libraries.
- [Performance](performance.md) Measure text lookups, byte output, array growth and compiler speed on unchanged programs.
- [Array safety](array-safety.md) Extend direct reads to nested containers and verify the whole driver, including native calls.
- [macOS linking](../../compiler/macho.hl) Use the generated symbol list in the standalone linker. Fall back to the system list if an object cannot be read.
