# Builds for Windows, iOS and Android

The [driver](../../driver/main.hl) accepts `build --target windows-arm64`
on macOS with [LLVM-MinGW](../self-hosting.md). Execute the resulting
program on Windows. The [mobile driver](../../driver/mobile.hl) accepts
`--target ios`, `--target ios-simulator` and `--target android`. The simulator
and Android launch commands need a running simulator or an Android device.

The [verified workload](portable-libraries.md#evidence-and-limits) uses
the same Arm64 library objects on macOS, Linux, a Windows 11 virtual
machine, the iOS simulator and an Android emulator. Windows x86-64 has
a separate test. See the [remaining checks](portable-libraries.md#platform-checks)
for native compiler execution, physical devices, signing and clean installs.
Verify each window, renderer and input path [separately](graphics.md#desktop-and-device-work-still-open).

## App metadata

Set `bundle-id` in `[apple]` in the app's `hilen.toml`. Hilen uses it to
generate the macOS and iOS bundle metadata. Add `url-schemes` for custom
links and `universal-links` for the domains the app opens. The compiler
generates the associated domains entitlement from those domains. Use
`macos-icon` for the path to the Mac icon and `macos-minimum-version` for
the deployment target. The Mac build places the bundle beside the
executable in `target`.

Set `orientation` in `[mobile]` to `portrait`, `landscape`, or `any`.
Hilen writes the corresponding orientation to the iPhone plist and Android
manifest.

A package that receives iOS push notifications can declare
`push-notifications = true` in `[apple]`. Hilen reads that requirement from
the packages resolved for the app target. Packages that send push
notifications from a server need no app capability.

Use `[app-store]` for the team, release version, build number, and icon.
In a [workspace](../packages.md#workspaces), put the Apple and mobile
settings in the root manifest. Use `app-store.project` to select the
member that `hl fly` archives.
`hl fly --archive-only` generates an unsigned archive. `hl fly` signs and
uploads the release with the configured App Store Connect account.

## Desktop graphics

The [Linux installation tests](../../tests/install/graphics.mk) separate the
machine building an app from the machine running it. The build needs a
C toolchain. The runtime has Cairo, display libraries and a Vulkan driver.
See the [desktop results](graphics.md#what-runs) for the limits of each run.

## Threads

The runtime uses POSIX threads and C atomics. Linux builds link
`libpthread` and `libatomic`. Each target needs to support atomic
operations on plain structs and 128-bit integers as well as smaller values.

An [async call](../../examples/threads/async.hl) creates a future. Its
body starts when the caller waits for it. Use `.await` in an async
function and `.join` in an ordinary function. Both `sleep` and channel
`receive` follow this rule. Use `try_receive` to check for a message
without waiting.

A future or task transfers a result that cannot be cloned only once.
A second `.await` or `.join` reports that the result has already been
taken. A `select` arm for that result receives `None`. When the result
supports cloning, each wait returns its own copy.

[Spawn](../../examples/threads/spawn.hl) schedules a call on the worker
pool. Leaving the block cancels unfinished work and waits for cleanup.
Cancellation takes effect at suspension points. A running calculation
without a suspension point runs to completion.
[Detach](../../examples/threads/detach.hl) lets a task outlive its block.
The runtime cancels remaining detached tasks at shutdown.

The pool starts on demand. It defaults to one worker per online logical
processor. Set `HILEN_WORKERS` to override the count. Each running or
suspended task on the pool reserves a 512 KiB stack including a guard
page on the native Unix runtime. It switches stacks with assembly on
Arm64 and x86-64 and `ucontext` on other architectures. The
[Windows runtime](../../std/windows/stack.c) uses fibers.

Use `lock.await`, `lock.join` or `try_lock` on a mutex. The resulting
`MutexGuard<T>` lets its owner load, store or update the value. Dropping
the guard releases the lock. A failed `try_lock` returns `None`.

## Networking

The [blocking](../../examples/network/tcp.hl) and
[async](../../examples/network/async_tcp.hl) examples use IPv4 sockets.
A task waits for socket readiness through kqueue on macOS and epoll on
Linux. A blocking call outside the task pool uses poll. The
[Windows runtime](../../std/windows/readiness.c) uses Winsock polling.

Build the portable TLS source with `make tls`. Run the
[HTTPS example](../../examples/network/https/main.hl) with
`hl run examples/network/https/main.hl` from the repository root.
For a release build, add `--release` after `hl run`. The example accepts
a certificate file and a key file after `--`.

The example sends three requests over one connection and exits.
The client shares up to 16 idle connections across the process. A request
can reuse a connection that has been idle for less than 8 seconds if
the host, port and trusted certificates match. `close_idle` closes the
idle connections for that destination. The server handles up to 100
requests per connection. Calling `stop` on its listener ends acceptance
of new connections and lets the workers finish.
