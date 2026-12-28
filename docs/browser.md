# Programs in a browser

`hl run --target web app` builds a program for the browser, starts a server
on this machine and prints a link. Open the link in a browser. The terminal
and the console of the page show what the program prints. The run ends with
`main` or with Ctrl C. Words after `--` are the arguments of the program.

`hl build --target web app` writes the page into `target/web`. The folder holds
`index.html`, `page.js` and the program as a `.wasm` file. Any web server can
serve it over https with these headers:

- `Cross-Origin-Opener-Policy: same-origin`
- `Cross-Origin-Embedder-Policy: require-corp`

A page needs Chrome 137, Firefox 153, Safari 27 or a newer version.

## The compiler

The first build for the browser loads
[wasi-sdk](https://github.com/WebAssembly/wasi-sdk) 35, about 190 MB, into
`~/.cache/hilen` and checks its digest. Set `WASI_SDK` to the folder of a
copy to use that one, like in a build with no network.

## What a page can do

`main`, each `Thread` and each worker of the task pool run in a Web Worker
with shared memory, so they use several cores. `main` can wait on a lock, and
a long calculation does not freeze the page.

A page can read files the user selects or drops. Call `Events.choose_file`
during a user action or handle `file_dropped` on the root view. Pass the
returned path to `read_file`, `read_bytes`, `file_info` or `open_file` in
read mode. The path expires when the window closes. Other local files,
writes, sockets and child processes are unavailable. `env` and `read_line`
give `None`. `platform` is `web`.

Local time comes from the browser. The runtime includes the shared
[Unicode and time zone data](../std/text_tables.c). Browser behavior
at zone transitions and Unicode boundaries needs target-specific tests.

Scripts that start with `#!` run in a page only with `hl run`. Tests run only
on this machine. The driver links the WebAssembly object from a
[portable library](packages.md). The web target accepts `hilen_window`,
`hilen_gpu` and `hilen_ui`. Other native libraries and binaries without
a compatible WebAssembly object stop the build.

## Graphics and input

One canvas fills the page. The browser controls its size. Use logical
dimensions for input and pixel dimensions for drawing. The page handles
input, keeps the window alive while a surface uses it and releases resources
on exit. Start text input on the window to receive text and composition
events. The [window test](../tests/web/window.hl) opens the window twice
and checks Unicode text input.

The [view tests](../tests/web/views.ts) cover drawing, text, file selection
and clipboard events. A page can render a panel without WebGPU. A device
request can fail even when the browser exposes `navigator.gpu`.
Check the result of `keep_awake` and use `screen_awake` to see whether
the browser still holds the lock.

The [media example in the tests](../tests/sources/graphics/media.hl)
opens a selected MP4, plays audio segments and reads camera frames.
Camera access requires permission. Check each frame request because
the user can revoke access while the stream is open.

## The parts

- [toolchain.hl](../driver/toolchain.hl) names the C compiler, the flags
  and the files of `std` for each target.
- [std/web](../std/web) replaces the C files of `std` that need an operating
  system. [stack.c](../std/web/stack.c) switches the stacks of tasks through
  the [JavaScript Promise Integration](https://github.com/WebAssembly/js-promise-integration).
- [page.ts](../std/web/page.ts) starts the threads and owns the window and
  WebGPU resources. It includes [drawing](../std/web/ui.ts),
  [file and clipboard access](../std/web/access.ts) and [media](../std/web/media.ts).
  Run `make web-page` after changing any of these files to write `page.js`.
- [page.hl](../driver/page.hl) writes the page and serves it.

## Tests

[The portable library test](../tests/web/portable.ts) removes the library
sources and checks the linked object hashes in two browser apps.

`make test-web WASI_SDK=folder` builds `std` with all warnings as errors and
runs it and a Hilen program in Node 26.

`make test-browser` runs programs with `hl run --target web` in a browser and
compares each one with a native run. Run `make install-formats` first. It
installs Chromium. Set `WEB_BROWSER` to `firefox` or `webkit` for another
browser of [Playwright](https://playwright.dev/).

Use the [sibling checkouts](roadmap/graphics.md#repeat-the-desktop-checks)
and a compiler from `make driver`. Set `WEB_HL` to an absolute path for
another compiler. Set `WASI_SDK` to the installed SDK to reuse it across
the isolated package caches.

- `make test-browser-graphics` creates local registries and tests window
  input, WebGPU, views and wake locks. Install the selected Playwright
  engine first. Chromium uses SwiftShader for rendering. Set
  `WEB_CHANNEL=chromium` for the wake lock test with full Chromium installed.
- `make test-browser-media` installs full Chromium. It needs
  [FFmpeg](https://ffmpeg.org/) with an Opus encoder. Audio is muted and
  the camera is simulated.

See the [browser results](roadmap/graphics.md#5-verify-browser-support)
for tested versions, unavailable adapters and remaining device checks.
