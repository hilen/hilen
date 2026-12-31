# Portable library files

Portable libraries are the [highest priority on the roadmap](index.md#highest-priority).

The next graphics checks cover [hardware and Safari](graphics.md#5-verify-browser-support).
Keep the same archives across systems. Verify the platform services,
installer and app separately. A packaged native library can still require
a platform implementation on the target.

- **Evidence**. [What works](#what-works) and [how to test each library](#test-for-each-library).
- **Libraries**. [Native dependencies](#native-dependencies) and [graphics](#graphics).
- **Targets**. [Platform checks](#platform-checks) and [debugging](#debugging).
- **Releases**. [Stable ABI](#stable-abi) and [distribution](#distribution).

## What works

A normal library build produces one `.hllib` with `arm64`, `x86_64` and
`wasm32` objects. An object contains the compiled code for one architecture.
Each app selects one object and links its own runtime. The app still needs
a build and a package for its operating system.

The [archive writer and reader](../../driver/archive.hl) use `HILENST3`
for universal objects and `HILENST4` when the archive carries headers.
The file contains the package name, public view, compiler signatures,
exports, dependency requirements, native link names, three objects and
a checksum. The [object selector](../../driver/universal.hl) checks the
architecture, native section and symbol tables, and WebAssembly linking
metadata. The Mac registry format `HILENST5` contains one Mac object.
The [publisher](registry.md) still uses that format on Apple silicon.

A portable build rejects host-selected Hilen declarations, platform-only
archives and native link requests outside the three graphics services.
The [import check](../../driver/portable_imports.hl) inspects undefined
symbols in Arm64 and x86-64 objects, including binary dependencies.
It allows runtime declarations, supported compiler helpers, library
symbols and declared `hl_` functions with bundled headers. It cannot
prove that every provider exists, that arbitrary C layouts match or
that all code paths behave identically. Test those on each system.

The [shared standard archive](../runtime.md#shared-standard-library-code)
covers six source files. Each app still links the target runtime and
may specialize public generics at build time.

- Linux and Android use the selected ELF object directly.
- [Apple conversion](../../driver/portable.hl) writes Mach-O for macOS,
  the iOS simulator or an iOS device. The device and simulator use different
  platform identifiers even on the same processor.
- [Windows conversion](../../driver/coff.hl) writes COFF. The
  [Windows driver](../../driver/windows.hl) adapts calls to the native
  runtime. The [runtime declarations](../../std/abi.h) also cover callbacks.
- Browser builds link the WebAssembly object with the browser runtime.
- [Mobile packaging](../../driver/mobile.hl) builds an Android package
  signed with a debug key, a signed simulator app or an iOS device app
  that still needs signing. The mobile app displays program output.
  This does not establish support for the separate window or graphics libraries.

### Evidence and limits

- The [portable workload](../../tests/sources/portable) links `log` and
  four test libraries, `relay`, `measure`, `pipeline` and `service`.
  The [log library](https://github.com/hilen/log) is a separate checkout.
- The five workload libraries and the shared standard library have
  matching archive hashes on macOS Arm64, Linux Arm64, Windows 11 Arm64
  in a virtual machine, the iOS Arm64 simulator and an Android Arm64
  emulator. The app ran on all five. The Windows app was cross-compiled
  on macOS. This test covers console programs.
- Five archives built on Windows ran on Windows x86-64, macOS ARM64,
  Linux x86-64, the iOS ARM64 simulator and an Android ARM64 emulator.
  The copied archives had matching hashes. Mac-built archives also ran
  on Windows x86-64 and Linux x86-64.
- The workload checks two clients, 131072 transferred bytes, two log
  files, nested values, mixed arguments, callbacks, errors, ten HTTP
  requests, two uploads, two downloads, 2048 tasks, 64 cancellations and
  eight buffer copies. Runs with 1, 2, 4 and 8 workers exited successfully
  and reported zero lists left. That counter does not measure native handles.
- The [browser test](../../tests/web/portable.ts) removes library sources,
  runs two apps in Chromium and compares the linked WebAssembly objects
  with the originals. It uses four libraries and exercises workers,
  callbacks, data and tasks. It does not exercise native sockets or files.
- The native Windows Arm64 compiler still needs an execution test.
  The iOS device build needs signing and a device run. Android needs
  a physical device run too.

### What counts as finished

A library is ready for a target when both consumer apps use the same
published objects, the operations pass without a developer installation,
and any unsupported features are documented and tested. Keep a target
open if the test silently skips, links a host dependency or only builds
the app. A successful test of one driver says nothing about another
driver in the same package.

## Test for each library

Keep one record per library and target. Record the compiler version, archive
hash, selected object hash before conversion, runtime version, build mode,
dependency versions, operation, expected result and observed result.
Distinguish a successful build, a successful link, a successful run and an
operation the platform cannot provide. Record missing inputs as untested.

1. Read the manifest, exported interface, native headers and build flags.
   List every external symbol, archive, executable, data file and operating
   system service the library needs. Include dependencies of dependencies.
2. Build the library and its dependencies once. Keep the original archives
   and their hashes. Copy only those files and the consumer app to an empty
   project with a fresh cache. Remove access to source folders, host-only
   headers, static libraries and helper executables.
3. Build two independent apps against those archives. Change one app and
   build again. Check compiler invocations and the linked objects. No
   library source should compile. Compare objects before Mach-O or COFF
   conversion, since conversion changes the bytes.
4. Run the operations below. Check returned values, persisted data, errors,
   cancellation and cleanup. For concurrent code use 1, 2, 4 and 8 workers.
   Check open files, sockets, child processes and native allocations as
   well as the Hilen list count.
5. Inspect the executable's imports and the package contents. Fail the
   test if a local installation supplied a dependency the package claims
   to contain. Repeat offline where the operation allows it.
6. For an unavailable service, check the exact error and when it occurs.
   Reject an incompatible object before linking. Return a clear error for
   an operation that needs a service unavailable at runtime.

Use [driver tests](../../driver/portable_tests.hl) for archive checks,
[package tests](../../tests/driver/packages.hl) for installation and
[build tests](../../tests/driver/build_modes.hl) for reuse. The SQLite and
TLS package tests need native inputs. Check that the operation actually ran.

## Native dependencies

Keep static linking by symbol name. Keep the tools in Hilen. Do not add Zig
or pack a separate C archive for every operating system into a library.
Compile portable C with the same target rules as generated code. Put
system calls, native handles and platform services behind runtime functions.

The [package targets](../../Makefile) prepare portable sources and
isolated test registries. A test fixture identifies a check to run.
Record its result for each target before marking that target complete.

### 1. Shared C support and databases

- [ ] Trace the generated header search paths and link flags in
  [build_library](../../driver/archive.hl) and
  [compiler_arguments](../../driver/main.hl). Separate headers that describe
  the portable interface from headers supplied by the build machine.
  Check the [project C build plan](c-build.md) and [C imports](import-c.md).
  Make a test fail if a host header changes a target's data layout.
- [ ] **[db](https://github.com/hilen/db)**. Inspect ownership across
  [database.c](https://github.com/hilen/db/blob/main/native/database.c) and the
  [runtime synchronization interface](../../std/hilen_sync.h). Exercise
  binding, nulls, binary values, pool exhaustion, timeout, cancellation,
  rollback and reuse after a failed query. Count live handles after close.
- [ ] **[sqlite](https://github.com/hilen/sqlite)**. The [configuration](https://github.com/hilen/sqlite/blob/main/native/config.h)
  sets `SQLITE_OS_OTHER` and omits write-ahead logging. Check the
  [file implementation](https://github.com/hilen/sqlite/blob/main/native/vfs.c) against
  [runtime storage](../../std/storage.c) on each target. Run the
  [persistence fixtures](https://github.com/hilen/sqlite/tree/main/tests/persistence) in
  separate processes. Check recovery after interruption, a read-only
  database, competing writers, temporary files, sync failures and locks
  released by process exit.
- [ ] **[postgres](https://github.com/hilen/postgres)**. Check the Hilen
  [startup](https://github.com/hilen/postgres/blob/main/startup.hl), [wire protocol](https://github.com/hilen/postgres/blob/main/wire.hl)
  and [value conversions](https://github.com/hilen/postgres/blob/main/values.hl) against
  a disposable server. Cover authentication, encrypted transport,
  hostname checks, arrays, timestamps, JSON and error recovery. Drop a
  socket in a transaction, cancel a query and verify the next pool user
  receives a usable connection.
- [ ] Run `make test-database-packages` and the [encrypted server checks](https://github.com/hilen/tls/blob/main/tests/secure/packages.mk).
  Verify that the [two-driver app](https://github.com/hilen/sqlite/blob/main/tests/persistence/both.hl)
  reads different expected rows from SQLite and PostgreSQL. Inspect the
  link map for duplicate symbols and host SQLite or libpq dependencies.

### 2. Crypto, TLS and their consumers

- [ ] **[crypto](https://github.com/hilen/crypto)** and **[tls](https://github.com/hilen/tls)**.
  Review the pinned [Mbed TLS and Monocypher inputs](https://github.com/hilen/crypto/blob/main/native/inputs.mk)
  and [TLS build](https://github.com/hilen/tls/blob/main/native/inputs.mk). Check licenses,
  digest verification, reproducible preprocessing and the update procedure.
  Exercise entropy, clocks, threads, sockets, certificate stores and file
  access on each target. Keep the certificate tools used by the tests
  separate from libraries loaded by the application.
- [ ] Run known-answer and interoperability tests for the exported hashes,
  signatures, message authentication and encodings. Check invalid inputs,
  streaming updates and cleanup after errors. Verify that failure to obtain
  system randomness reaches the caller.
- [ ] Test a local TLS client and server with a trusted test certificate.
  Cover an untrusted issuer, wrong host, expired certificate, timeout,
  partial reads and writes, connection reuse and shutdown. Check that the
  app does not load a host OpenSSL installation.
- [ ] **[jwt](https://github.com/hilen/jwt)** and **[otp](https://github.com/hilen/otp)** depend
  on `crypto`. Verify token signing and validation, expiry, malformed input
  and fixed-time one-time password examples through the compiled dependency.
- [ ] **[web](https://github.com/hilen/web)** depends on `tls`. Verify requests,
  response bodies, redirects, uploads, downloads, cancellation and reuse
  over HTTPS. The plain HTTP test in `service` does not cover this path.

### 3. XML, regular expressions and Unicode

- [ ] **[xml](https://github.com/hilen/xml)**. Compare the [portable Expat build](https://github.com/hilen/xml/blob/main/native/inputs.mk)
  with the expected event order for streamed and whole documents. Check
  escaping, serialization, malformed input, callback errors and cleanup.
- [ ] **[regex](https://github.com/hilen/regex)**. The [build](https://github.com/hilen/regex/blob/main/native/inputs.mk)
  uses musl sources. Check captures, byte offsets, empty matches,
  optional groups, invalid patterns and multibyte text on every target.
  Run both parsers with the [parser fixture](https://github.com/hilen/xml/blob/main/tests/parsers/main.hl).
- [ ] **Unicode and time zones**. Regenerate the [tables](../../std/data/inputs.mk)
  from verified inputs. Check all four normalization forms, display width,
  unknown zones, transition boundaries, skipped and repeated local times.
  Run [normalization](../../tests/sources/normalization.hl) without ICU.
  Verify the generated data range and behavior outside it on each target.

### 4. File formats

[formats](https://github.com/hilen/formats/blob/main/formats.hl) sends requests to a child
process through the runtime. HTML, mail, PDF and plist use this service.
Archive and diff have separate implementations. The
[document package tests](https://github.com/hilen/formats/blob/main/tests/documents/packages.mk)
exercise both groups. Keep service availability and archive portability
as separate results.

- [ ] **formats**. List the operation names, inputs, outputs and errors.
  Move the operations into portable code or a platform service. Test with
  Node, the helper, a browser executable and temporary storage unavailable.
  Check that failures leave no temporary files.
- [ ] **[archive](https://github.com/hilen/archive)**. Pack and unpack a directory,
  round-trip gzip bytes and reject corrupt data and paths outside the destination.
- [ ] **[diff](https://github.com/hilen/diff)**. Generate a unified diff, apply it
  and compare the bytes. Check a mismatched input and missing final newline.
- [ ] **[html](https://github.com/hilen/html)**. Render a document with fonts and
  images to PNG and PDF. Check dimensions, missing resources and whether
  the target needs a browser service.
- [ ] **[mail](https://github.com/hilen/mail)**. Parse headers, multiple body parts,
  encoded text and attachments. Compare decoded bytes and filenames.
- [ ] **[pdf](https://github.com/hilen/pdf)**. Create, reopen, count and edit pages.
  Check a malformed document and verify the resulting page content.
- [ ] **[plist](https://github.com/hilen/plist)**. Encode and decode nested values,
  dates, bytes and Unicode. Check unsupported types and invalid input.
- [ ] **[log](https://github.com/hilen/log)**. Keep the existing rotation test as a
  control. Add a read-only destination, concurrent writes and shutdown
  with buffered entries. Check the declared behavior without file access.

## Graphics

Follow the [graphics roadmap](graphics.md) for the full test procedure
and remaining work. The native toolchains include the window, rendering
and view libraries. The compiler selects them in [runtime links](../../driver/graphics.hl).
The application still needs system services on its target.

- [x] Run the same local registry on Apple silicon and Linux x86-64.
  Build two geometry consumers and exercise compiled window, rendering
  and view packages after offline edits.
- [x] Run the [clean Debian test](../../tests/install/graphics.mk).
  Separate the C toolchain needed to build from the runtime dependencies.
- [x] Link [compiled graphics packages](graphics.md#1-link-one-browser-app)
  and deliver browser input. Run the panel on three engines and
  [WebGPU rendering](graphics.md#3-render-and-recover) on SwiftShader.
- [ ] Complete the [view and device checks](graphics.md#4-run-views-with-the-same-packages).
- [ ] Complete the [desktop and device checks](graphics.md#desktop-and-device-work-still-open).
  Record each native backend separately from the browser engines.

## Platform checks

- [ ] **Browser**. Use [the browser plan](webassembly.md) for the main
  thread and browser imports. Provide a fetch-based web client and define
  storage, persistence and quota errors. Test reload, cancellation and
  denied access. Give clear errors for native server sockets and child
  processes. Repeat the local registry checks with signed public releases.
- [ ] **Windows**. Repeat the isolated toolchain test on a fresh machine
  with no MSYS2 installation. The tested host had MSYS2 installed but
  excluded it from the search path. Confirm creation and reading of file
  and directory links on an account with permission. The restricted account
  verified reading a link, a junction and the creation error. Exercise
  redirected streams, large pipes, native callbacks and task cancellation.
  Run the compiler on Windows Arm64 and test outside a virtual machine.
- [ ] **iOS**. Sign and provision the device build with an authorized team.
  Install and launch on a physical device. Test app storage, local network
  permission, background and foreground transitions, relaunch and crash
  reports. Check the explicit error for child processes.
- [ ] **Android**. Test a physical ARM64 device. Verify installation,
  storage, network access, rotation, process restart and cleanup. Separate
  the debug key, diagnostic options and debuggable manifest from a release
  signing and packaging path.
- [ ] **Toolchains**. Test fresh installations on macOS, Linux and Windows.
  Check that the selected Clang supports all three object targets. Verify
  the [bootstrap](../../bootstrap/install.sh), [Nix build](../../default.nix)
  and [container build](../../Dockerfile) without extra developer tools.
  Check missing SDKs and tools for useful errors.

## Debugging

Debug archives preserve source locations and frame information. The
[debug fixture](../../tests/sources/debug_library) checks two extra stack
frames and removal of an unused function. Live LLDB stepping from the app
into the library and back passed on Linux. On macOS, breakpoints resolved
through the public executable and its adjacent debug bundle. Source lookup
also passed on Windows and in the mobile debug files.

- [ ] Repeat live source stepping on macOS, Windows and the mobile targets.
  Verify source mapping when the publisher and consumer use different
  directories. Check behavior when sources are absent.
- [ ] Check runtime traces through callbacks, async tasks, optimized builds
  and mixed old and new archives. Verify native Windows exception unwinding
  independently of Hilen's frame-pointer walk.
- [ ] Extend the [Mach-O](../../driver/portable.hl) and
  [COFF](../../driver/coff.hl) tests with large libraries, many sections,
  data symbols, page boundaries and unsupported relocation offsets. Remove
  unused functions without discarding live constants. Check both debug and
  release output, including a switch between them in the same project.
- [ ] Verify WebAssembly source mapping and breakpoints in a browser.
  Confirm which metadata remains when debug information is disabled.

## Stable ABI

The application binary interface, or ABI, defines how separately compiled
code calls functions and shares values. Universal archives carry no ABI
version requirement. The compiler uses one calling convention and checks
dependency signatures. Rebuild libraries and applications together when
the memory layout or calling convention changes. Compatibility across
compiler versions is a future goal.

- [ ] Define the supported compiler versions and compatibility period.
  Separate a change to the archive format from a change to calling rules,
  a new runtime feature and a change to the public interface.
- [ ] Specify symbol names, argument order, return values, size, alignment,
  enum tags, field offsets, ownership, mutation, cleanup and callbacks in
  both directions. Check [symbol generation](../../compiler/library.hl),
  [C emission](../../compiler/emit.hl), [calls](../../compiler/emit_values.hl)
  and [interface generation](../../driver/library.hl) together.
- [ ] Cover signed and unsigned narrow values, booleans, small enums,
  128-bit values, mixed integer and floating point arguments, arguments
  beyond the register limit, nested structs, option and result values,
  closures and generic specializations. Include nonzero high bits, negative
  values and allocations owned by the other side.
- [ ] Record the runtime features an object requires. Reject unsupported
  features, calling conventions and dependency signatures before linking.
  Name the package, missing feature and supported version in the error.
  Keep platform-sized C types, variable arguments, thread-local storage
  and system data symbols out of the portable boundary.
- [ ] Test released compiler pairs in both directions. Build with the
  older compiler and consume with the newer one, then reverse the roles.
  Mix both generations in one app. Compare results and ownership after
  calls. Check that an implementation-only update works and a changed
  signature or layout is rejected. Two builds of one revision are
  insufficient evidence.
- [ ] Keep fixtures for `HILENST2`, `HILENST3`, `HILENST4` and the
  [legacy export reader](../../driver/library_file.hl). Test missing,
  reordered, truncated and corrupt objects, wrong architecture, unknown
  versions and old lock files. Keep reading a public view separate from
  claiming the old binary can link.

### Version decisions to record

- Which released compilers must read each archive and which older readers
  must reject it? Keep the oldest supported reader and writer as fixtures.
- Which changes require a new ABI tag? Include a change to an ownership
  rule even if the Hilen types printed in the public view are identical.
- Can a new runtime satisfy an older feature requirement? Define the
  supported direction and test the opposite direction for a clear error.
- Can an app mix a source dependency, a legacy binary and a universal
  binary with the same transitive dependency? Select one compatible
  implementation or report the conflicting requirements.

## Distribution

- [ ] Trace [publishing and resolution](../../driver/registry.hl),
  [uploads](../../driver/upload.hl), [project loading](../../driver/project.hl)
  and [cache reuse](../../driver/cache.hl). A universal release uses
  `universal.hllib`. Supplying a native folder still selects a target-specific
  release. Inventory headers, static archives, tools and licenses in those
  folders. Remove a side file only once its replacement passes the operation
  tests above.
- [ ] Keep the compiler and the sibling registry's `bundle.hl` and
  `upload.hl` in agreement on accepted formats, object validation,
  sizes, hashes and duplicate handling. Test the registry's pinned Hilen
  checkout as well as the sibling checkout used for local builds.
- [ ] Check binary-only publication for source disclosure. Public generics
  retain template bodies so the app can specialize them. Inspect public
  metadata and debug paths. Keep ordinary implementation bodies private.

- [ ] Keep every signed release immutable. Define how a compatible build is
  selected when the same sources have several builds. Preserve existing
  lock entries and caches. Test a compatible dependency upgrade without
  rebuilding consumers and an incompatible upgrade with a clear error.
- [ ] Decide whether to download one architecture at a time. If supported,
  bind each object and the shared metadata to the signed index. Verify
  partial downloads, interrupted transfers, offline reuse and a second
  architecture using the same lock file.
- [ ] Repeat the [package tests](../../tests/driver/packages.hl) and
  `tests/roundtrip.sh` in an isolated registry. Cover source and binary-only
  releases, signatures, checksum failures, fresh and offline installs,
  duplicate publication, withdrawal, pinned installs, catalog and source
  browsing. Check older releases after each change.
- [ ] Before release, record the supported targets, unavailable operations
  and compiler versions. Update package, browser, self-hosting and installation
  instructions. Choose rollout order and new package versions. Verify
  rollback with existing locks. Live publication and deployment need
  separate authorization.

## Design notes

### How one object travels

The [portable flags](../../driver/portable.hl) reserve the Apple platform
register on ARM64 and avoid out-of-line atomic helpers. The
[compiler invocation](../../driver/universal.hl) requests position-independent
code on native targets, emits a section per function and preserves frame
pointers. The Android linker needs position-independent references for
tables of pointers. On x86-64 the portable code avoids the red zone, the
area below the stack pointer that Windows callers cannot rely on.

The [runtime builder](../../driver/runtime.hl) caches the runtime for the
target, toolchain, flags and runtime sources. Each app links that runtime
and the selected objects by name. System libraries and device services
belong to the target. Linux has no separate musl target in this plan.

### Calls across the boundary

- Keep variable argument lists, platform-sized types such as `long` and
  `wchar_t`, and direct references to `stdout` or `stderr` out of the
  portable interface. Use fixed-width values and opaque handles.
- Apple and Linux ARM64 disagree about some register and stack positions.
  See `library_arguments` and `result_type` in the
  [emitter](../../compiler/emit.hl). A narrow result can need widening
  to 32 bits. A wide argument or small arguments in a long parameter list
  can require indirect passing. Check the
  [boundary examples](../../tests/sources/portable/boundaries.hl).
- On Windows x86-64, preserve the System V convention on calls between
  portable objects. Use the Windows convention at the system boundary.
  Check function pointers, worker entry points and callbacks as well as
  ordinary calls. On Apple targets account for the leading underscore
  on external symbols.
- Keep output, process exit, the environment, allocation, number parsing
  and wide arithmetic behind [core.h](../../std/core.h). Check the
  [wide integer examples](../../tests/sources/emission/wide.hl) and
  inspect undefined symbols for compiler helpers. Include division,
  remainder and conversion from floating point.
- Verify generated C with the compiler headers and the Hilen runtime
  headers alone where no external interface is declared. Keep the
  [emission tests](../../tests/sources/emission) and self-host build
  comparisons in the compiler checks.

## Sources and background

- [Microsoft, x64 calling convention](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170)
- [Microsoft, x64 software conventions](https://learn.microsoft.com/cpp/build/x64-software-conventions)
- [Raymond Chen, a tour of x86-64 with the roles of its registers](https://devblogs.microsoft.com/oldnewthing/20220831-00/?p=107077)
- [GCC, x86 function attributes](https://gcc.gnu.org/onlinedocs/gcc-13.2.0/gcc/x86-Function-Attributes.html)
- [Microsoft, abstract data models](https://learn.microsoft.com/windows/win32/winprog64/abstract-data-models)
- [Apple, major 64-bit changes](https://developer.apple.com/library/content/documentation/Darwin/Conceptual/64bitPorting/transition/transition.html)
- [MacPorts ticket, the linker of macOS skips an ELF file](https://trac.macports.org/ticket/64174)
- [darwin-dev list, the leading underscore on Mach-O](https://lists.apple.com/archives/darwin-dev/2004/Nov/msg00072.html)
- [Microsoft, PE format, the archive section](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format)
- [x/sys commit, raw syscalls are not a supported ABI on Darwin](https://go.googlesource.com/sys/+/45d26eb94bf33c7922ce3a86c8e5428d9d5193b1)
- [golang-nuts, Go on macOS uses libc](https://groups.google.com/g/golang-nuts/c/uX8eUeyuuAY/m/CfhlczbrAwAJ)
- [SysWhispers4, system call numbers between builds of Windows 11](https://www.mintlify.com/JoasASantos/SysWhispers4/advanced/syscall-table-updates)
- [Cosmopolitan](https://github.com/jart/cosmopolitan)
- [Cosmopolitan, `libc/calls/write.c`](https://github.com/jart/cosmopolitan/blob/master/libc/calls/write.c)
- [Cosmopolitan, `libc/dce.h`](https://github.com/jart/cosmopolitan/blob/master/libc/dce.h)
- [Cosmopolitan, `libc/sysv/syscalls.sh`](https://github.com/jart/cosmopolitan/blob/master/libc/sysv/syscalls.sh)
- [Hacker News, GPU drivers need dynamic libraries](https://hn.nuxt.dev/item/46762882)
- [Hugging Face, Mozilla on flags of Windows Defender](https://huggingface.co/Mozilla/llava-v1.5-7b-llamafile/discussions/7)
