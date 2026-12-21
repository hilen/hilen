# Programs in a browser

`hl run --target web app` builds a program for the browser, starts a server
on this machine and prints a link. Open the link in a browser. The terminal
and the console of the page show what the program prints. The run ends with
`main` or with Ctrl C. Words after `--` are the arguments of the program.

`hl --target web app` writes the page into `target/web`. The folder holds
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

A page has no files, sockets or child processes. Functions that need them
return an `Err`, like `cannot read notes.txt: a browser has no files`.
Functions with no `Result` give an empty answer, so `file_exists` is `false`
and `env` is `None`. `read_line` gives `None`. `platform` is `web`.

Local time comes from the browser. The runtime includes the shared
[Unicode and time zone data](../std/text_tables.c). Browser behavior
at zone transitions and Unicode boundaries needs target-specific tests.

Scripts that start with `#!` run in a page only with `hl run`. Tests run only
on this machine. The driver links the WebAssembly object from a
[portable library](packages.md). A library that needs native link
dependencies or only supplies a binary for another system stops the build.

## The parts

- [toolchain.hl](../driver/toolchain.hl) names the C compiler, the flags
  and the files of `std` for each target.
- [std/web](../std/web) replaces the C files of `std` that need an operating
  system. [stack.c](../std/web/stack.c) switches the stacks of tasks through
  the [JavaScript Promise Integration](https://github.com/WebAssembly/js-promise-integration).
- [page.ts](../std/web/page.ts) starts the threads and answers the calls of
  the program. Run `make web-page` after a change to write `page.js`.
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
