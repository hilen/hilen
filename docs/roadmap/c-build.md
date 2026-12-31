# C files and library folders in a project

A library can name one source file under `native` with `portable-c`.
The [archive builder](../../driver/archive.hl) compiles it with the
generated code for each object target. A universal archive can include
interface headers. An `import C` with a library name also requests a
link dependency. The [graphics runtime](../../driver/graphics.hl) resolves
the installed window, GPU and view libraries for native apps.

For a portable library, put system calls behind runtime functions.
The [import check](../../driver/portable_imports.hl) reads undefined
symbols in both native objects. A header alone cannot authorize an
arbitrary system function. Use the supported graphics services for
windowing and rendering. Test the final link and execution on each target.

## Native dependency table

In `hilen.toml`, the `[native]` table maps package names to version
constraints. The driver runs `pkg-config` for compiler and linker flags.
The [Wayland client](../../tests/sources/wayland/hilen.toml) sets a minimum
version. Use `"*"` to accept any installed version.

## Remaining work

- [ ] Define how a project declares multiple C files, include directories
  and library folders. Resolve paths relative to the manifest. Reject
  conflicting headers, missing files and duplicate symbols before linking.
- [ ] Separate code compiled for every target from code that needs a system
  framework. Exercise the same project as a source dependency and as a
  compiled package with the source folder absent.
- [ ] Verify cache reuse after an app edit. Replace one header, library
  or build flag and check that only affected outputs change. Test the
  [graphics package fixtures](../../tests/sources/graphics) and the
  [regex benchmark](../../benchmarks/extra/patterns.h) with no global include path.
