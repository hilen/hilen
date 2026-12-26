# Building Hilen with Hilen

The [compiler](../compiler/hilen.toml) checks Hilen and generates C.
The [driver](../driver/hilen.toml) reads projects,
invokes the system C compiler and runs tests.

## Build and install

Run `make install` from the repository root on macOS or Linux. It installs
`hl` to the `hl` already on the search path, or else to `~/.local/bin/hl`.
`HL_INSTALL` names another place.

First [install.sh](../bootstrap/install.sh) looks for a C compiler that
knows `-std=c23`. On Linux it installs what is missing with apt, dnf or
pacman, through sudo: GCC 14 or newer with its C++ library, binutils,
diffutils and the C library headers. On macOS the compiler comes with the Xcode command line
tools. The script links the compiler, `as`, `ld` and `cat` into
`target/tools`.

Library builds also need Clang with ARM64, x86-64 and WebAssembly targets.
Set `HILEN_CLANG` to its executable to choose a specific installation.
Use `-g` to keep source locations in the archive and `-g0` to omit them.
On macOS the driver links the debug bundle beside the app executable.

`make driver` builds the seed compiler from the C files and headers
that an earlier compiler wrote, in [bootstrap/compiler](../bootstrap/compiler).
The seed builds the current compiler. That compiler builds the next one,
which repeats the build in a separate directory.

The final two builds must produce the same file names and identical bytes
for every C file and header. Each build has a separate home folder.
Its search path contains only `target/tools`.
The verified executable is `target/self-host/hl`.

To refresh the bundled seed, build `driver` into an empty output folder
with a compiler that supports the current source. Copy `program.c` and
`program.h` from that output and the matching runtime C files and headers
from the `std` folder beside the archive printed by `hl prepare-std`. Keep only C sources and
headers in `bootstrap/compiler`. Verify the new seed with `make driver`.

Hilen reports its own diagnostics and native build errors. To see warnings
from the C compiler, pass a flag such as `-Wall`.

`make install` then installs the verified compiler and prepares the static
runtime with `hl prepare-std`. When the system `cc` is older than the
compiler the script found, `hl` is a small script that puts that compiler
first on the search path as `cc`. Every program `hl` starts gets that search
path too, so a Rust build there links C++ with that compiler, and the script
installs the C++ library of that compiler when it lacks one. The first build in an empty cache also
prepares the runtime with `/usr/bin/ar`, or with the `ar` on the search path
where `/usr/bin/ar` is missing, like on NixOS. The linker takes the object files
it needs from `libhilen.a`. See [packages](packages.md) for registry builds
and imports.

`make test-install` runs `make install` in fresh containers of Ubuntu 24.04,
Debian 13, Fedora and Arch Linux, then builds and runs a program with the
installed `hl`. It also links a program with `-lstdc++` through the `cc`
that `hl` puts first on the search path.

## Measure self-compilation

Build a release compiler from each revision with the same native tools.
Use both executables on a single snapshot of the driver, compiler and
standard library. Run `hl c driver` to time C generation. Run
`hl driver OUTPUT` with a fresh directory for each complete build.
The [driver profile](../driver/hilen.toml) selects `-O1` by default.
An explicit `-O0` is a separate measurement.

Warm up both compilers, alternate their order and report the median
of repeated pairs. Run the resulting compilers on the same input and
compare the C they produce. Different compiler revisions can generate
different code for the first build. See the [performance roadmap](roadmap/performance.md).

## Graphics toolchains

With sibling checkouts of `window`, `gpu` and `ui`, the
[graphics targets](../bootstrap/graphics.mk) build their native packages
in that order on Apple silicon and Linux x86-64. `make install` copies
the libraries beside the compiler under `lib/hilen/graphics`. The launcher
uses its own location to find them. A checkout without these projects
or a prepared graphics folder can still install the console compiler.

`make graphics-toolchain` produces an archive under `target`. Extract
`bin` and `lib` under the same prefix and put its `bin` on the search
path. The app builder needs a C23 toolchain and system headers.
The app does not need the sibling projects. On Linux, Cairo and the
display and Vulkan drivers are runtime dependencies.

On a Linux host with a Nix store, the release target builds the compiler
in [Debian](../bootstrap/graphics.Dockerfile) so its loader is available
outside the build machine. The native graphics archives must be built
first. See [the installation checks](roadmap/graphics.md#repeat-the-desktop-checks)
for the isolated builds and offline tests.

## Linux compiler image

Run `docker build -t hilen:local .` at the repository root. The
[Dockerfile](../Dockerfile) builds the seed and uses it to compile the
driver. The final image includes GCC, Clang, `/usr/local/bin/hl`
and the standard library prepared by `hl prepare-std`.

Run `docker run --rm --network none --read-only hilen:local hl prepare-std`
to check that the runtime archive is ready. The command prints its path.

For a shared builder, tag the image with the source commit and pin the
published digest in the application's Dockerfile. Run `hl .` in the
application directory. Mount the package cache at
`/root/.cache/hilen/packages` to keep the image's runtime cache visible.

## Windows and mobile builds

The [Windows build](../tests/sources/x64/Makefile) uses LLVM-MinGW for
the native compiler and runtime. If that Clang lacks WebAssembly, keep a
second Clang with all three targets available for library builds.
`hl --target windows-arm64 app` builds an ARM64 executable on Windows.

On macOS with Xcode, use `hl run --target ios-simulator app` with a
booted simulator. Set `HILEN_SIMULATOR` to select a device. The device
build from `hl --target ios app` needs signing before installation.

For native simulator graphics, run `make graphics-ios-simulator` with
the graphics checkouts beside Hilen. Set `HILEN_GRAPHICS_RUNTIME` to
`target/graphics-ios`. The driver uses its `ios-simulator` subfolder for
the iOS window, Dawn and UI archives. Supply simulator builds of any
native libraries declared by the app. Simulator bundles carry their own
application identifier for Keychain access.

For an iPhone release, run `make graphics-ios` for the device graphics
archives and build the app's native dependencies for iPhone OS.
`hl fly` builds an ARM64 release, signs it with Xcode, exports an IPA,
and returns after App Store Connect accepts the upload.
`hl fly --archive-only` creates an unsigned archive for local checks.

Set `name`, `bundle-id`, `team`, `version`, `build`, and the path to a
1024 by 1024 PNG `icon` in the `[app-store]` table of `hilen.toml`.
Use `project` for a nested app, `native-prefix` for its device
libraries, and `graphics-runtime` for the graphics archive directory.
Set `uses-non-exempt-encryption` to the app's export declaration.
Use `hl fly --help` for signing credentials and the other fields.

iPhone HTTPS clients use Apple's system trust when no explicit CA is
configured. Test the signed app's Google sign-in on an iPhone, through
account selection, the return to the app, and session restoration after
reopening it.

For Android, set `ANDROID_HOME` to an SDK with platform 35, build tools
and platform tools. Set `ANDROID_NDK_HOME` if the NDK is outside the SDK.
Put the JDK tools and `zip` on the search path. The driver builds a
debug-signed ARM64 package. Use `hl run --target android app` with a running
emulator or attached device. See the [platform checks](roadmap/portable-libraries.md#platform-checks)
for the limits of the tested configurations.

## Tests

For routine pushes, run `make check`. It runs `make fmt` before `make smoke`.
Run `hl fmt` from the repository root to format Hilen files in place.
It includes tracked files and new files that Git does not ignore.
It skips symbolic links. Pipe source text to `hl fmt` to format one file
on standard output without writing to disk.
The installed `hl` builds the compiler from the current checkout without
optimization. That compiler builds and runs a program with a nested library.
The [smoke test](../tests/driver/smoke.hl) checks the output and verifies
that the compiler rejects a call to a private function.

Run `make check-full` only for major compiler changes. It runs
`make test-driver` and checks spelling.

Run `make test-driver` to build the compiler, prepare TLS, crypto
and SQLite and run the Hilen packages. The [TLS build](../libraries/tls/native/inputs.mk)
uses the verified sources in the [crypto build](../libraries/crypto/native/inputs.mk).
`make package-tls` also copies the license. See [programs in a browser](browser.md#tests)
for the browser tests and [packages](packages.md#prepare-the-official-packages)
for the separate library checks.

The test runner sets `HILEN_TEST_COMPILER` to the verified executable.
The [self-compilation test](../tests/self_host/main.hl) repeats the
build in an isolated folder and compares generated files.
For a separate comparison of deterministic programs, the
[integration runner](../tests/integration/runner.hl) accepts a
different compiler through `HILEN_COMPARE_RUNTIME`.

## Select tests

Use `hl test tests/integration --list` to see the registered names without building.
Use `--filter` for part of a name or `--test-name` for an exact match.
A selection with no matches fails. The runner reports all failures after the run.

For a single test, `hl test --build-only --test-name NAME PROJECT` prints
the test index and the path to the executable. Pass the index as its argument.
In Codeloom, click the run button for a Hilen test to run it normally.
Shift-click to preview a view test. Both use the compiler in the run command.

## Recursive functions

Hilen can infer `Void` across a chain of recursive calls when a path through
the cycle ends without a value. A visitor that loops over children can use
this form. A function that only returns its own call still needs a return type.
