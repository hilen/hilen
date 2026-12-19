# Roadmap

- [Project C files](c-build.md) Compile C sources and search project library folders.
- [Native graphics](gpu.md#the-flat-wrapper) Use wgpu-native through a C wrapper on macOS.
- [Browser builds](webassembly.md) Add C imports, the web client and packages to programs in a browser.
- [Browser graphics](gpu.md#in-the-browser) Implement the same wrapper in TypeScript over WebGPU.
- [Windows, iOS and Android](platforms.md) Compile, link and package apps for each target.
- [Portable libraries](portable-libraries.md) Use one `.hllib` across targets.
- [Stable ABI](portable-libraries.md#stable-abi) Link libraries built by different Hilen compiler versions.
- [Package registry](registry.md) Publish locally built libraries and download matching binaries.
- [`import C`](import-c.md) Support structs, callbacks and raw pointers.
- [Operators](operators.md) Add `-=`, `*=`, `/=`, `%=` and `--`.
- [Performance](performance.md) Profile the benchmark where Hilen trails most.
- [Array safety](array-safety.md) Prove memory safety for every valid sequence of calls.
- [macOS linking](../../compiler/macho.hl) Use the generated symbol list in the standalone linker. Fall back to the system list if an object cannot be read.
