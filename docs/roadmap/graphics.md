# Portable graphics

Compiled window, rendering and view packages run in a browser. See the
[browser results](#5-verify-browser-support) for the limits of each run.
Next, verify hardware WebGPU and Safari on macOS and iOS.

## What runs

The Arm64 window and rendering tests use the same portable objects on
macOS, Linux, Windows, the iOS simulator and the Android emulator.
The [pixel test](https://github.com/hilen/gpu/blob/main/tests/portable/main.hl)
checks offscreen drawing and image readback. Linux uses SwiftShader on
X11 and Wayland. The macOS builder checks Metal layer resizing with a
simulated window. Visible macOS desktop interaction and physical mobile
devices need separate checks.

The [package tests](../../tests/sources/graphics/packages.mk) use one local
registry. It contains manifests, indexes, dependency locks where needed
and `universal.hllib` files. The archive hashes match on macOS arm64 and
Linux x86-64. The native implementations belong to the
[toolchain](../../bootstrap/graphics.mk). They differ by platform.

- [x] `gm` 0.2.0. [Geometry](../../tests/sources/graphics/geometry.hl)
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
- [x] macOS windows submit the shared UI draw list directly to the GPU.
  The CodeLoom workspace checks text pixels at both display scales and
  verifies linked scrolling between the source and generated panes.
- [x] The compiler finds the installed libraries without extra linker flags.
  Moving the installation, removing the window library, restoring it and
  changing its contents exercise discovery, diagnostics and cache reuse.
  Offline builds compare the linked objects across edits. Runs with 1, 2,
  4 and 8 workers report zero Hilen lists left. Native allocations and
  operating system handles require separate measurements.

## Repeat the desktop checks

The source revisions for the desktop checks are
[gm](https://github.com/hilen/gm/tree/a3830986177375634d3e3c2e5b4281e4ae74a018) under `../libs/gm`,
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

For the browser tests, use the geometry, window and GPU revisions in
[the desktop setup](#repeat-the-desktop-checks) with this
[view checkout](https://github.com/hilen/ui/tree/2fe53df645c4ea6504753897ce854230fc5c3bd0).
Build local packages from those sources. The public registry is separate.

### 1. Link one browser app

- [x] The [selector](../../driver/universal.hl) accepts `hilen_window`,
  `hilen_gpu` and `hilen_ui`. The [linker](../../driver/graphics.hl)
  leaves native archives out of the web build. The [import checker](../../driver/web_graphics.hl)
  rejects unknown window and GPU operations and incompatible signatures.
- [x] The [package test](../../tests/web/portable.ts) uses a fresh cache
  and a local binary-only registry. It compares selected WebAssembly objects
  byte for byte with their archives. Two window apps use the same release.
  One rebuilds after an edit with the registry offline. Geometry needs no GPU.
- [x] The [page](../../std/web/page.ts) owns the canvas, handles and device.
  Hilen runs in workers. The page signals completion through shared memory.
- [ ] Extend the signature checks to individual view operations. Exercise
  invalid offsets, memory growth, stale handles and concurrent calls from
  multiple workers. Check compatibility across compiler versions.

### 2. Open a window and deliver events

- [x] The [window test](../../tests/web/window.ts) checks two open and close
  cycles, a 1.5 device scale, tap coordinates, drag rejection, cancellation,
  key order, repeats, page resize and listener cleanup. A second window
  and a resize requested by the app return errors.
- [x] The [typing test](../../tests/sources/graphics/typing.hl) checks
  multibyte deletion and entry of Lithuanian, Japanese and Hebrew text.
  Chromium also exercises composition, cancellation and interruption on blur.
  Firefox and WebKit insert the committed strings directly.
- [ ] Test composition on physical keyboards and mobile devices, browser zoom,
  moving between displays, edge taps and dragging outside the canvas.

### 3. Render and recover

- [x] The [rendering app](../../tests/web/gpu.hl) embeds the same triangle
  shader as the desktop app. The [pixel test](../../tests/web/gpu.ts)
  reads a 256 by 256 texture and checks the center and corner. Both the
  256 by 256 and 67 by 19 uploads match every byte after row padding.
- [x] Chromium with SwiftShader presents before and after resize, skips
  a hidden canvas and resumes on restore. Tests cover invalid shaders,
  short uploads, a foreign pipeline, unavailable and refused devices,
  a rejected surface format and close during setup or drawing.
- [x] Destroying the device during drawing or upload reports device loss.
  A new device draws again. Tracked devices, textures and configured
  canvases return to zero.
- [ ] Repeat on hardware. Check real driver loss, tab suspension and
  recovery. Record the adapter and pixels for each engine.

### 4. Run views with the same packages

- [x] The [panel](../../tests/sources/graphics/panel.hl) checks layout,
  text, an SVG, touch handling, resize and PNG and QOI round trips.
  [Frames](../../tests/sources/graphics/frames.hl) checks a supplied image,
  disconnection, JPEG, GIF, a rectangle batch and WebGPU presentation.
- [x] The [drawing test](../../tests/sources/graphics/drawing.hl) covers
  curves, strokes, winding, gradients, borders, opacity groups, shadows,
  blur and cropping. The [comparison](../../tests/web/views.ts) checks
  solid pixels and compares six images against macOS arm64. Mean maximum
  channel error per pixel must stay below 2 out of 255. Gradients and
  blur allow 10 levels per pixel, crops 1 and nearest-neighbor cuts 0.
  For paths, layers and shadows, at most 3 percent of pixels may differ
  by more than 16 levels. Gradient text uses color coverage checks.
- [x] The [Apple adapter](../../driver/apple/canvas.c) accounts for the
  different spacing of float arguments on the stack in portable arm64
  objects and native macOS calls for gradients, borders and shadows.
- [x] Thai font registration and reset, system fallback, mixed fonts,
  combining marks and right-to-left text have measurement or pixel checks.
- [x] The [access test](../../tests/sources/graphics/access.hl) uses a
  browser file chooser and synthetic drop and clipboard events. It checks
  cancellation, names, binary reads, seeking, read-only access and expiry.
  A simulated clipboard verifies text and image writes and refused cuts.
- [x] The [media test](../../tests/web/media.ts) checks a selected MP4,
  frame colors after seeking, two muted audio segments, a media seek
  handler, camera permission denial, capture, revocation and reopening.
  Chromium uses a simulated camera. The test checks track and audio cleanup.
- [x] The [wake lock test](../../tests/web/awake.ts) checks shared requests,
  inactive and hidden pages, restoration, revocation, reload and a late
  grant after close. Forced permission outcomes use test doubles.
- [ ] Check physical cameras, audible output, real clipboard permission
  prompts, media keys and physical display sleep. Test additional codecs,
  audio track selection, inline text objects, explicit glyphs, animated
  images and chart surfaces. Track unsupported calls separately.

### 5. Verify browser support

- [x] The [runner](../../tests/web/browser.ts) records browser and adapter
  details, errors and remaining workers. The [server test](../../tests/web/server.ts)
  omits each isolation header separately and both together. A second app
  starts in the same page after a refused wake lock.
- [x] Chromium 161 and Firefox 162 on macOS and WebKit 27.2 on Linux pass
  geometry, window input, panel, drawing, typing, file and simulated
  clipboard checks. The Linux drawing run checks browser samples only.
- [x] Full Chromium and Firefox acquire and release real browser wake locks.
  Chromium headless shell and Linux WebKit report permission denial.
  All three engines pass the simulated lifecycle checks.
- [x] Chromium uses SwiftShader for pixel and frame tests. Full Chromium
  reports an Apple Metal adapter in the capability check. Firefox has no
  adapter in the test environment. Linux WebKit has no WebGPU interface.
  Both report the expected error and skip GPU rendering.
- [ ] Run Safari itself on macOS and iOS. Check real hardware rendering,
  cancellation during navigation, and repeated use under memory pressure.
  Repeat with signed releases from the public registry.

See [browser test commands](../browser.md#tests) for setup and execution.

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
  Use [Clutter](https://github.com/hilen/clutter) to check disk discovery,
  junctions, protected paths, large lists and the interactive disk map.
  Test signed replacement and restart from the Rust installer with the
  [shared updater](https://github.com/hilen/updater).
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
