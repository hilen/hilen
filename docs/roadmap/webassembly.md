# Browser builds

`hl --target web` builds a program and the standard library for
[the browser](../browser.md). Still needed:

- A function of an `import C` block comes from a `name.js` in the browser.
  Calls that change the page go to its main thread.
- The [web client](../../libraries/web) loads through `fetch`.
- The [registry](registry.md) and `hl publish` accept `web` as a target.
- The window and GPU libraries get a browser version, see
  [gpu.md](gpu.md#in-the-browser).
