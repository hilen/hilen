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
The [thread examples](../../examples/threads) cover workers, mutexes,
channels and atomic counters.
