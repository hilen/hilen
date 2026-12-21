# Browser builds

`hl --target web` builds a program and the standard library for
[the browser](../browser.md). The [portable browser test](../../tests/web/portable.ts)
checks that two Chromium apps link the original WebAssembly objects with
the library source files removed. See the
[remaining browser checks](portable-libraries.md#platform-checks).

## Remaining work

- Follow the [graphics implementation order](graphics.md#browser-implementation-order).
  Resolve supported imports, attach a canvas, deliver input, read back a
  rendered image and run the panel. Keep unsupported native dependencies
  as explicit build errors.
- Implement the [web client](../../libraries/web) through `fetch`.
- Verify that the [registry](registry.md) installs a universal release
  into a browser project and reuses the locked object offline.
- Define storage, reload and quota behavior for browser apps.
- Record [browser results](graphics.md#5-verify-browser-support) for each engine.
  Keep a successful WebAssembly link separate from a rendered frame.
