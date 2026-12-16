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
