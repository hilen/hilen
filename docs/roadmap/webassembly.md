# Browser builds

`hl --target web` builds a program and the standard library for
[the browser](../browser.md). The [portable browser test](../../tests/web/portable.ts)
checks that two Chromium apps link the original WebAssembly objects with
the library source files removed. See the
[remaining browser checks](portable-libraries.md#platform-checks).

## Remaining work

- Define how a browser implementation supplies a function declared in
  `import C`. Route calls that change the page to its main thread.
- Implement the [web client](../../libraries/web) through `fetch`.
- Verify that the [registry](registry.md) installs a universal release
  into a browser project and reuses the locked object offline.
- Define storage, reload and quota behavior for browser apps.
- Implement browser window and rendering services as described in the
  [graphics plan](gpu.md#in-the-browser).
