# Building Hilen with Hilen

Hilen development, builds, tests, benchmarks, app checks, and deployments use
macOS ARM64 only unless another target is explicitly requested. A deployment
to “everywhere” follows the same scope. Compiler rollouts cover the macOS
environments on m1, m5, and kotik. On m1, run builds and tests through `far`.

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
tools. The script links the compiler, `clang`, `ar`, `as`, `ld` and `cat` into
`target/tools`.

Universal library builds need Clang with ARM64, x86-64 and WebAssembly targets.
The isolated compiler builds use Clang to prepare the shared standard library.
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

On macOS, `make stage` checks the compiler and builds the edit hook
from its sources in an isolated folder. Set `HL_EDIT_HOOK` to the hook
project if it lives outside the default checkout. Prepare the local regex
dependency with its package Makefile when the manifest uses a path.
The check requires both an allowed command and a rejected edit.
For m1, set `HL_CHECK_RECEIPT` on the builder and on m1 to bind the
check to the hook inputs and both compiler files.

The installer saves the previous executable beside the live one and
switches files by rename. It restores the backup if a live check fails.
`make rollback` restores the backup without starting either compiler.

The `tests/self_host` harness also copies the driver test inputs into its
isolated tree. Keep embedded workspace manifests, member sources and local
registry packages available at the same relative paths as in the checkout.

To refresh the bundled seed, build `driver` into an empty output folder
with `hl build driver OUTPUT`. Copy `program.c` and
`program.h` from that output and the matching runtime C files and headers
from the `std` folder beside the archive printed by `hl prepare-std`. Keep only C sources and
headers in `bootstrap/compiler`. Verify the new seed with `make driver`.

Hilen reports its own diagnostics and native build errors. A failed
function body gives one error, and the compiler continues checking other
functions. The compiler reports the error that leaves each function check.
It drops errors from lookups that the checker recovers from. A call that fails
because its function already failed gives no extra error. The parser shows
the unexpected token and what it expected.

The resolver dispatches expressions and statements to separate checks.
The C emitter also handles expression and statement forms in separate
methods. Each recursive step keeps the locals for the form it is handling.
A macOS driver built with `-O0` has a 64 MiB stack. When the driver runs
out of stack while compiling a deeply nested program, it can report
`error: the recursion is too deep, the stack is full`.

Compiler diagnostics carry a file, line, column and message. The command
line prints located errors as `path:line:column: message`. The language
server uses the fields to publish all diagnostics for each affected file.

To see warnings from the C compiler, pass a flag such as `-Wall`.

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
`hl build driver OUTPUT` with a fresh directory for each complete build.
The [driver profile](../driver/hilen.toml) selects `-O1` by default.
An explicit `-O0` is a separate measurement.

Warm up both compilers, alternate their order and report the median
of repeated pairs. Run the resulting compilers on the same input and
compare the C they produce. Different compiler revisions can generate
different code for the first build. See the [performance roadmap](roadmap/performance.md).

## Graphics toolchains

On Apple silicon the [graphics targets](../bootstrap/graphics.mk) build
the window, graphics and speech archives from sibling library checkouts.
The view library uses the registry. The speech build verifies its source
archives before compiling the recognizer. Use `GRAPHICS_ROOT` to select
the library directory.

`make install` copies the native archives and licenses under
`lib/hilen/graphics`. The launcher finds them relative to its own location.
A checkout without those projects can still build the console compiler.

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
published digest in the application's Dockerfile. Run `hl build .` in the
application directory. Mount the package cache at
`/root/.cache/hilen/packages` to keep the image's runtime cache visible.

## Windows and mobile builds

The [Windows build](../tests/sources/x64/Makefile) uses LLVM-MinGW for
the native compiler and runtime. If that Clang lacks WebAssembly, keep a
second Clang with all three targets available for library builds.
To cross-compile on macOS, put the macOS distribution of
[LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw) on the tool search
path. The driver uses `aarch64-w64-mingw32-clang` and `llvm-ar`.
Run `hl build --target windows-arm64 app`. Transfer
`app/target/windows-arm64/app.exe` to Windows on Arm for execution.
The cross target supports building only. See [platform tests](roadmap/platforms.md).

On macOS with Xcode, use `hl run --target ios-simulator app` with a
booted simulator. Set `HILEN_SIMULATOR` to select a device. The device
build from `hl build --target ios app` needs signing before installation.

Hilen prepares the shared graphics runtime and native libraries on demand
and caches them for the selected SDK. Run `hl prepare-ios` to fill the
simulator cache ahead of a build. Use `hl prepare-ios ios` for the device
cache. A project can set `display-name` in its `[package]` table to name
its app in the launcher. Simulator bundles carry their own application
identifier for Keychain access.

`hl fly` builds an ARM64 release, signs it with Xcode, exports an IPA,
and returns after App Store Connect accepts the upload.
`hl fly --archive-only` creates an unsigned archive for local checks.

Set `name`, `bundle-id`, `team`, `version`, `build`, and the path to a
1024 by 1024 PNG `icon` in the `[app-store]` table of `hilen.toml`.
Use `project` for a nested app. In a [workspace](packages.md#workspaces),
set it to the app member and put the Apple and mobile settings in the
root manifest. For custom native libraries, set
`HILEN_IOS_NATIVE_PREFIX` to a directory with `lib/pkgconfig`. In an
App Store release manifest, `native-prefix` and `graphics-runtime`
select a custom library directory and graphics runtime.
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

On macOS, rebuilding a program publishes a fresh signed executable and
updates the link at its usual path.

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
and SQLite and run the Hilen packages. The [TLS build](https://github.com/hilen/tls/blob/main/native/inputs.mk)
uses the verified sources in the [crypto build](https://github.com/hilen/crypto/blob/main/native/inputs.mk).
`make package-tls` also copies the license. See [programs in a browser](browser.md#tests)
for the browser tests and [packages](packages.md#prepare-the-official-packages)
for the separate library checks.

The test runner sets `HILEN_TEST_COMPILER` to the verified executable.
Integration fixtures keep separate working directories and package caches.
On Unix they share the compiled standard library through the runtime cache.
The [self-compilation test](../tests/self_host/main.hl) repeats the
build in an isolated folder and compares generated files.
For a separate comparison of deterministic programs, the
[integration runner](../tests/integration/runner.hl) accepts a
different compiler through `HILEN_COMPARE_RUNTIME`.

## Select tests

Use `hl test tests/integration --list` to see the registered names without building.
Use `--filter` for part of a name or `--test-name` for an exact match.
A selection with no matches fails.

The runner starts one test process per available logical core while tests are queued.
Use `--jobs 1` for a serial run, or set `HILEN_TEST_JOBS` to choose a default limit.
The runner prints the results in test order and reports failures after the run.

On macOS and Linux, the runner can reuse a test executable and its list of
tests before type checking. It checks the compiler, sources, embedded files
and folders, and native build inputs. If an input changes or the cache is
unavailable, the runner builds as usual. Every selected test runs again.

For a single test, `hl test --build-only --test-name NAME PROJECT` prints
the test index and the path to the executable. Pass the index as its argument.
In Codeloom, click the run button for a Hilen test to run it normally.
Shift-click to preview a view test. Both use the compiler in the run command.

## Find unread assignments

Run `hl unread FILE` to list unread assignments in a source file. Run
`hl unread FOLDER` to scan its projects and standalone source files.
The scan includes test bodies and uses the host platform and default
features. Each result gives the path, line, column and name. The last line
gives the total. The exit code is 0 for a complete scan with no results and
1 when there are results. A scan that could not check an input reports the
error on standard error and exits with 2 if it found no results.

The scan includes new names from assignments, typed declarations and
guards. Reassigning a name with `=` does not read it. Parameters, loop
bindings, pattern bindings and fields are excluded. The scan lists resolved
bodies, including template specializations the checker can reach.
`[custom drop]` marks a type with its own Hilen or native drop hook. This
includes runtime handles such as tasks and mutex guards. Ordinary builds reject
unread assignments. The scan can read code that predates either the
closure or assignment rule. If a body fails to resolve, the scan still
reports assignments from bodies it could resolve. [`_ = value`](ownership.md#discard-an-assigned-value)
discards the result immediately and creates no binding for the scan.

## Find and rewrite bare closures

The compiler requires braces around closures. Run
`hl closures <file or folder>` to list bare closures in older code. It prints one
`file:line:column` per location and a total. Exit status 0 means the scan
found no bare closures. Status 1 means it found at least one, and status 2
means a source could not be checked.

The scan checks the host platform and the project's default features, with
and without test code. It finds closures in template bodies that the checker
instantiates. A folder scan includes workspace members. It reads dependency
locks without updating them.

Run `hl closures --rewrite <file or folder>` to add braces in place. The
command moves the last argument behind the call where the grammar allows
it, and otherwise leaves the closure in its argument position. A successful
rewrite exits with status 0. Comments and whitespace outside the edits
are preserved. Function and method names passed as values need no edit.
The command groups a trailing closure's expression in parentheses when
its first token can start a match pattern. This keeps forms such as
`items.map { (Row {}) }` unambiguous.

## Recursive functions

Hilen can infer `Void` across a chain of recursive calls when a path through
the cycle ends without a value. A visitor that loops over children can use
this form. A function that only returns its own call still needs a return type.
