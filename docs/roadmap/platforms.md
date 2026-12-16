# Builds for Windows, iOS and Android

- Now: a build compiles with the `cc` of the machine it runs on, so it builds
  programs only for that machine. Windows is not checked.
- Needed: a target for each of Windows, iOS and Android, with the C compiler,
  the link step and the app package each one needs.
- Blocks: the GPU library on phones and on Windows.

## Threads

The runtime uses POSIX threads and C atomics. Linux builds link
`libpthread` and `libatomic`. Each target needs to support atomic
operations on plain structs and 128-bit integers as well as smaller values.

An [async call](../../examples/threads/async.hl) creates a future. Its
body starts when the caller waits for it. Use `.await` in an async
function and `.join` in an ordinary function. Both `sleep` and channel
`receive` follow this rule. Use `try_receive` to check for a message
without waiting.

[Spawn](../../examples/threads/spawn.hl) schedules a call on the worker
pool. Leaving the block cancels unfinished work and waits for cleanup.
Cancellation takes effect at suspension points. A running calculation
without a suspension point runs to completion.
[Detach](../../examples/threads/detach.hl) lets a task outlive its block.
The runtime cancels remaining detached tasks at shutdown.

The pool starts on demand. It defaults to one worker per online logical
processor. Set `HILEN_WORKERS` to override the count. Each running or
suspended task on the pool reserves a 512 KiB stack including a guard
page. Stack switching uses assembly on Arm64 and x86-64 and `ucontext`
on other architectures.

Use `lock.await`, `lock.join` or `try_lock` on a mutex. The resulting
`MutexGuard<T>` lets its owner load, store or update the value. Dropping
the guard releases the lock. A failed `try_lock` returns `None`.

## Networking

The [blocking](../../examples/network/tcp.hl) and
[async](../../examples/network/async_tcp.hl) examples use IPv4 sockets.
A task waits for socket readiness through kqueue on macOS and epoll on
Linux. A blocking call outside the task pool uses poll.

Build the native TLS library from the repository root with
`cargo build -p hilen_tls --locked`. Run the [HTTPS example](../../examples/network/https/main.hl)
with `hl run examples/network/https/main.hl` from the same folder.
For a release build, use `--release` for both commands. The example uses
OpenSSL to make a temporary localhost certificate in memory. It also
accepts a certificate file and a key file after `--`.

The example sends three requests over one connection and exits.
The client shares up to 16 idle connections across the process. A request
can reuse a connection that has been idle for less than 8 seconds if
the host, port and trusted certificates match. `close_idle` closes the
idle connections for that destination. The server handles up to 100
requests per connection. Calling `stop` on its listener ends acceptance
of new connections and lets the workers finish.
