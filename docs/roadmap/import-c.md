# C bindings and Wayland

## What works on Linux

The [binding tests](../../tests/integration/c.hl) cover typed handles,
ownership transfer, nullable references, callbacks, buffers and error
returns. [Clang](https://clang.llvm.org/) reads declarations from headers.
Use the [native dependency table](c-build.md) for system packages.

Hilen enums with multiple payloads share storage after the tag.
The [layout tests](../../tests/sources/emission/main.hl) check the size of
a compiled enum and copying of cases with arrays and text. Rebuild compiled
libraries for [the current binary interface](portable-libraries.md#stable-abi).

The [Wayland generator](../../tools/wayland/main.hl) reads protocol XML.
It emits client requests, listeners and server event senders.
The `requests` mode takes a comma-separated list such as
`wl_compositor:7,wl_surface:7,wl_region:7`. Each number caps the request
version. Without a number the generator uses version 1. The generated
tables use the server callback signatures from the protocol headers.
The [Wayland library](https://github.com/hilen/wayland) keeps the native
bindings private. Its tests use private sockets and separate applications. Both the
[handwritten client](../../tests/sources/wayland/main.hl) and the
[generated client](../../tests/sources/wayland/generated-client/check.hl)
can receive registry events and bind the compositor.

Run `make test-wayland` with the Wayland development headers, Clang and
[pkg-config](https://www.freedesktop.org/wiki/Software/pkg-config/).
Set `WAYLAND_XML` to the core protocol file if discovery fails. The live
client tests need `WAYLAND_DISPLAY`. Without it they skip the connection.
The [server test](../../tests/sources/wayland/generated-server/check.hl)
checks a generated enum.

## Remaining work

- [x] Run a Wayland server on a private socket. Generate request handlers,
  connect a client, exchange requests and events, then disconnect each
  side first in separate tests. Check object and file descriptor cleanup.
- [ ] Exercise nullable event arguments, protocol versions and extension
  dependencies. Generate bindings for desktop windows and layer shell.
  Show a panel that reserves space and moves between outputs.
- [ ] Check each callback signature and context position against its
  header. Test cancellation during a callback, simultaneous delivery
  from worker threads and destruction while a callback is pending.
  Verify that borrowed values cannot escape through closures or containers.
- [ ] Extend [header imports](../../driver/native_imports.hl) to nested
  records, fixed array fields and platform-dependent integer widths.
  Check field offsets, alignment and return values against C on Linux
  arm64 and x86-64. Reject unsupported layouts before invoking the linker.
- [ ] Test shared libraries built separately with the new enum layout.
  Cover nested results, inactive cases with cleanup, and a dependency
  built for an incompatible binary interface.
- [ ] Measure native allocations and open descriptors across repeated
  connections. Check the [graphics tasks](graphics.md#desktop-and-device-work-still-open)
  separately from registry communication.

## Linux desktop libraries

- [ ] Add bounds-checked memory mappings with automatic cleanup. Handle
  truncated backing files and wait for Wayland to release a buffer before
  reusing it.
- [ ] Expose the Linux event loop for file descriptors, timers and thread
  wakeups. Measure idle wakeups and redraws.
- [ ] Add descriptor passing to Unix sockets. Check partial reads,
  truncated control messages and cleanup on failure.

Keep raw pointers out of application code. Variadic imports remain deferred.
