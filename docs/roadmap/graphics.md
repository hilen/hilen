# Portable graphics

Start with [browser imports](#1-link-one-browser-app). The first result
should be a page that opens a canvas, receives a pointer event and exits
from a compiled `window` package. Add drawing before porting views.

## What runs

The [package tests](../../tests/sources/graphics/packages.mk) use one local
registry. It contains manifests, indexes, dependency locks where needed
and `universal.hllib` files. The archive hashes match on macOS arm64 and
Linux x86-64. The native implementations belong to the
[toolchain](../../bootstrap/graphics.mk). They differ by platform.

- [x] `gm` 0.1.0. [Geometry](../../tests/sources/graphics/geometry.hl)
  checks nested fields, edge inclusion, positioning and color conversion.
  [Round trips](../../tests/sources/graphics/roundtrip.hl) pass rectangles,
  colors and three-byte values through a second compiled library.
- [x] `window` 0.3.0. [Two open and close cycles](../../tests/sources/graphics/windows.hl)
  check logical and pixel dimensions and resize. The native test injects
  resize, scale, keyboard, pointer and quit events. On a virtual X11 display
  the [input app](../../tests/sources/graphics/input.hl) receives a click at
  41, 53 and a press and release of A through the window system.
- [x] `gpu` 0.3.0. [Offscreen drawing](../../tests/sources/graphics/render.hl)
  compiles a shader. The [surface app](../../tests/sources/graphics/surface.hl)
  presents before and after resize on X11 with software Vulkan. A separate
  Metal layer test covers presentation and resize on macOS.
- [x] The [native pixel test](https://github.com/hilen/gpu/blob/main/tests/pixels.c)
  reports the selected adapter. Apple M4 Pro and Nvidia RTX 4090 both return
  center RGB 116, 153, 181 and corner RGB 3, 5, 13. The full uploaded image
  matches on readback. Destroying the device makes subsequent operations
  fail. This exercises an explicit destroy, not a physical driver reset.
- [x] `ui` 0.2.0. The [panel](../../tests/sources/graphics/panel.hl) checks
  layout, an SVG, text entry, a tap, resize, redraw and two image encodings.
  [Frames](../../tests/sources/graphics/frames.hl) checks a supplied camera
  frame, disconnect, JPEG, GIF, a rectangle batch and offscreen presentation.
  The Linux library defines all 140 functions in the tested header. Each
  feature still needs its own behavior checks.
- [x] The compiler finds the installed libraries without extra linker flags.
  Moving the installation, removing the window library, restoring it and
  changing its contents exercise discovery, diagnostics and cache reuse.
  Offline builds compare the linked objects across edits. Runs with 1, 2,
  4 and 8 workers report zero Hilen lists left. Native allocations and
  operating system handles require separate measurements.

## Repeat the desktop checks

The source revisions for the desktop checks are
[gm](https://github.com/hilen/gm/tree/6e0fa49e302820b6d1966e3ff4c1ed9326f9b2dd) under `../libs/gm`,
[window](https://github.com/hilen/window/tree/5b8eee1c5b77ee092c3bb26d3d49f9d00a5ab2d9) under `../window`,
[gpu](https://github.com/hilen/gpu/tree/470158bda7ebb0fcdb2c24f959a6e1e4916cb0e1) under `../gpu` and
[ui](https://github.com/hilen/ui/tree/8e29e44f512c29aea166c5bee2dad1da92a41f0b) under `../ui`.
Record the compiler revision and any local changes before building.
Start with an empty local registry. Keep public releases unchanged.

1. Build the compiler and native services with `make graphics-toolchain`.
   Inspect the target archive for the launcher, compiler, three libraries
   and their licenses. Check the Linux executable interpreter and all
   runtime search paths. A path into a builder's Nix store can prevent the
   compiler from starting on another system.
2. Run `make publish-graphics` once with a compiler that can produce all
   three object targets. The test stages a copy of the view manifest with
   a versioned geometry dependency. Copy the registry unchanged to each
   machine. Compare the SHA-256 digest of every archive after transfer.
3. Run `make build-installed-graphics` with that registry. Use
   `GRAPHICS_REGISTRY` for a location other than `target/graphics-registry`.
   Check the exit status before running `make test-installed-graphics`,
   `make test-geometry` and `make test-graphics`. Inspect the link maps
   and imports saved beside the test apps. Keep runtime dependencies
   separate from development headers and source trees.
4. For the [isolated Linux tests](../../tests/install/graphics.mk), run
   `make -f tests/install/graphics.mk build-clean-graphics` and then
   `make -f tests/install/graphics.mk test-clean-graphics`. Use the same
   registry setting. The Debian consumer has a C compiler and system
   headers but no graphics development packages. The second container
   receives only executables and the shader. It has no compiler or
   development packages. Both application stages run without network access.
5. For hardware readback, set `HILEN_REQUIRE_HARDWARE=1` for the native
   pixel test and record the adapter. Keep software rendering, hardware
   readback and presentation to a display as separate results.

## Browser implementation order

### 1. Link one browser app

- [ ] Inventory each symbol used by the selected WebAssembly objects.
  Start in [object selection](../../driver/universal.hl),
  [runtime links](../../driver/graphics.hl), [toolchain flags](../../driver/toolchain.hl)
  and [page startup](../../std/web/page.ts). The selector currently rejects
  every nonempty native link list for the web target.
- [ ] Define a list of supported browser services. Map each supported
  symbol to its WebAssembly import module, name and argument types. Keep
  rejecting unknown libraries and unsupported symbols. Include the package
  and missing operation in the error. Never pass a native archive to the
  WebAssembly linker.
- [ ] Pass handles as table indexes. Define a null handle, ownership,
  retain and drop, duplicate drop behavior and how to reject a stale index.
  Check lengths and offsets before copying text or bytes. Recreate memory
  views after memory growth. Define who frees each returned string.
- [ ] Keep page and input operations on the main thread. Run Hilen in the
  existing worker. Pick the owner of the canvas and GPU resources before
  transferring it. Route work from other workers to that owner. Resume
  a waiting worker on success, error or cancellation. Never block the
  browser main thread waiting for a worker.
- [ ] Extend the [portable browser test](../../tests/web/portable.ts).
  Install a pinned release into an empty cache, hide the sources, build two
  apps, edit one and rebuild offline. Compare each selected object with
  the original `wasm32` bytes. Check that the generated module imports
  only the agreed services. A geometry-only app must start without WebGPU.

### 2. Open a window and deliver events

- [ ] Implement the [window interface](https://github.com/hilen/window/blob/main/window.hl)
  in TypeScript. Attach a canvas to the page. Return layout size in CSS
  pixels and drawing size in device pixels. Test fractional scale, zoom,
  changing displays and a zero-sized or hidden page.
- [ ] Route pointer down, movement, release and cancellation to the correct
  window. Translate page coordinates into canvas coordinates. Check taps
  near each boundary, dragging outside the canvas and pointer capture.
- [ ] Preserve key down and up order, repeats, modifiers, focus loss and
  text composition. Test a non-English keyboard, a pasted string and an
  interrupted composition. Clear held keys and pointer capture on blur.
- [ ] Trigger redraw on exposure and resize on changes to the drawing
  size. Return an explicit error for app-requested browser window resize.
  Define the result of opening a second window. Close and reopen without
  duplicate listeners, pending callbacks or stale handles.
- [ ] Drive events through the browser. Wait for the app to acknowledge
  each event and verify its coordinates and order. A timeout bounds a
  failure. Elapsed time cannot prove the page is ready.

### 3. Render and recover

- [ ] Implement the [device and surface calls](https://github.com/hilen/gpu/blob/main/gpu.hl)
  over `navigator.gpu`. Connect adapter, device and pipeline promises to
  the worker. Check unavailable WebGPU, refused adapter, unsupported
  texture format, invalid shader and a device request cancelled by close.
- [ ] Bundle the same [triangle shader](https://github.com/hilen/gpu/blob/main/examples/triangle/triangle.wgsl)
  as a browser resource. The native fixture reads a file. Provide the
  shader bytes to the browser without assuming local file access.
- [ ] Draw to a 256 by 256 texture. Wait for command completion and buffer
  mapping. Remove row padding and check channel order, alpha, center and
  corner pixels. Upload an asymmetric image and compare every byte. Repeat
  with an odd width. Reject a short buffer and a pipeline from another device.
- [ ] Present to the canvas, resize and check the new dimensions and pixels.
  Skip a zero-sized frame and resume on a size event. Test hiding the tab,
  restoring it and closing while a frame is in flight.
- [ ] Lose the device during upload and drawing. Reject pending operations
  once, discard stale resources and create a fresh device and surface.
  Repeat creation and disposal and check that resource counts return to
  baseline. Report validation errors and device loss separately.

### 4. Run views with the same packages

- [ ] Map the [view interface](https://github.com/hilen/ui/blob/main/native/hilen_ui.h)
  by feature. Start with canvas state, clipping, transforms, fills, text
  measurement, glyph drawing, images and presentation. Track implemented,
  unsupported and untested operations individually.
- [ ] Run the panel and frames workloads. Check bounds, hit testing, typed
  text, focus, selection, image dimensions and pixel changes after a tap.
  Test font fallback, combining characters, right-to-left input, large
  scale and redraw after changing a font or image.
- [ ] Cover gradients, paths, opacity groups, shadows, blur, image cropping,
  animation frames, chart surfaces and batches. Compare reference regions
  with documented tolerances. Keep exact comparisons for transferred bytes.
- [ ] Check clipboard, file selection, audio, video, camera, media keys
  and display sleep requests separately. Test permission granted, refused,
  revoked and unavailable. Release streams, timers, event listeners and
  object URLs on close. A supplied camera frame does not test camera access.

### 5. Verify browser support

- [ ] Extend the [browser runner](../../tests/web/browser.ts) to record
  browser version, adapter, feature availability, console errors, worker
  errors, test outcome and cleanup. Use the isolation headers in the
  [browser guide](../browser.md). Check a page missing each header.
- [ ] Run Chromium, Firefox and WebKit separately. Run Safari itself on
  macOS and iOS before claiming Safari support. Mark skipped adapters,
  unsupported features and software rendering explicitly.
- [ ] Repeat online installation, offline edits, reload and cancellation.
  Verify that a failed initialization leaves the page usable. Run a second
  app in the same page and check that the first app receives no events.

## Desktop and device work still open

- [ ] **macOS.** Use a fresh guest with Apple command-line tools and no
  Homebrew paths. Exercise a real Cocoa window under a logged-in desktop.
  Drag between displays, change scale, type, close and reopen. The empty
  home test and Metal layer test do not cover those conditions.
- [ ] **Linux.** Repeat on a physical X11 desktop and a Wayland compositor.
  Test hardware presentation, window manager close, keyboard layouts,
  high density scaling, clipboard and display sleep. Check missing Cairo,
  Vulkan loader, driver and display separately. Verify media controls
  with a desktop player and a real camera with denied permission.
- [ ] **Distribution.** Repeat the clean install on other Linux families
  and architectures. Build from fresh sibling checkouts, then rebuild
  after changing a native header or implementation. Compare the installed
  archives with the new outputs. Test an older runtime and a newer package
  together and report incompatible interfaces before linking.
- [ ] **Windows.** Provide window handles and presentation for the selected
  backend. Verify resize, monitor scale, Unicode input, readback, device
  removal and cleanup on x86-64 and ARM64. Check installation without a
  development environment on the runtime machine.
- [ ] **iOS and Android.** Attach a surface to the native view. Test
  rotation, safe areas, touch cancellation, the software keyboard, app
  suspension, resume and surface recreation. Run on signed physical
  devices. Record emulator and simulator results separately.
- [ ] **Release evidence.** Follow the [common checks](portable-libraries.md#test-for-each-library)
  for every target. Record package versions, source revisions, toolchain
  and runtime identities, object hashes before conversion, build mode,
  linked libraries, observed output and the exact missing operation for
  every unsupported feature. Keep public registry publication separate
  from local verification.
