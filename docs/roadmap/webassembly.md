# Browser builds

`hl build --target web app` builds a program and the standard library for
[the browser](../browser.md). The [portable browser test](../../tests/web/portable.ts)
checks the selected WebAssembly bytes against the original archives.
Pinned graphics packages from a local registry run in Chromium, Firefox
and WebKit. One window app rebuilds after an offline edit. See the
[remaining browser checks](portable-libraries.md#platform-checks).

## Remaining work

- Complete the [graphics checks](graphics.md#browser-implementation-order)
  for hardware rendering, Safari, physical devices and unsupported view calls.
- Implement the [web client](https://github.com/hilen/web) through `fetch`.
- Verify that the [public registry](registry.md) installs a signed universal release
  into a browser project and reuses the locked object offline.
- Define storage, reload and quota behavior for browser apps.
- Repeat the [browser checks](graphics.md#5-verify-browser-support) on
  new engines and adapters. Record linking, rendering and cleanup separately.
