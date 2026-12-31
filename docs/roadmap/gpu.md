# GPU library

The [gpu package](https://github.com/hilen/gpu) uses Dawn by default on
Apple silicon and Android. Windows Arm64 uses wgpu-native with Direct3D 12.
Linux Arm64 uses wgpu-native with a static SwiftShader software renderer. See the
[graphics roadmap](graphics.md) for tested
configurations, the browser implementation order and open device checks.
The [pixel test](https://github.com/hilen/gpu/blob/main/tests/pixels.c)
checks shader drawing, image transfer and behavior after device destruction.

## The choice

- The API is WebGPU.
- On macOS, both native implementations use Metal.
- Hilen reaches it through a flat C wrapper, the way it reaches SQLite.
- The browser runtime uses TypeScript to provide the same functions over
  `navigator.gpu`.
- Shaders are written in WGSL.

## Why WebGPU

No native graphics API runs on all 6 targets.

- iOS has Metal only. Its only Vulkan is MoltenVK, which implements part of
  Vulkan and which Khronos deprecated.
- macOS has Metal. KosmicKrisp, a conformant Vulkan 1.4 on top of Metal 4, runs
  only on Apple silicon with macOS 26.
- Android has Vulkan as its main API, on 85% of active devices. OpenGL ES gets
  no new features there.
- D3D12 runs only on Windows.
- Browsers have no Vulkan, Metal or D3D12, only WebGPU and WebGL2.

WebGPU is the 1 API on all 6. On native a library maps it to D3D12, Metal or
Vulkan. In a browser it is the API of the browser itself.

### Why not OpenGL

GL runs everywhere, but the level all targets share is OpenGL ES 3.0.

- WebGL2 is OpenGL ES 3.0.
- iOS has OpenGL ES 3.0 at most, and Apple deprecated it in iOS 12.
- ANGLE, the usual GL on Apple, gives OpenGL ES 3.0 on Metal but not 3.1.

So there are no compute shaders and no storage buffers on Apple or in browsers.
Apple and Android add nothing new to GL.

### Why not Vulkan

- Browsers have no Vulkan.
- On iOS there is only MoltenVK. Khronos no longer maintains it, the community
  keeps it on a best effort basis, and it gets no new Vulkan versions or
  extensions. Khronos removes `VK_KHR_portability_subset`, the extension
  MoltenVK reports its gaps with, from the Vulkan headers.
- With Vulkan as the main API, iOS still needs Metal and the browser still
  needs WebGPU or WebGL2.

## WebGPU in browsers

On by default:

- Chrome 113+ on Windows, macOS and ChromeOS.
- Chrome 121+ on Android 12+.
- Chrome on Linux with Intel Gen12+ from 144, and with NVIDIA on Wayland from
  147.
- Safari 26 on macOS, iOS and iPadOS.
- Firefox 141+ on Windows and 147+ on Apple silicon Macs.

Not on by default:

- Firefox on Linux, on Intel Macs and on Android.
- Safari before 26.
- Chrome on Linux with other GPUs, Chrome on Windows on ARM, and phones with a
  Samsung Xclipse GPU.

Chrome has an opt-in compatibility mode that runs WebGPU on OpenGL ES 3.1, on
Android first. A browser without WebGPU gets no GPU from this library. Reaching
it would take a second backend on WebGL2.

## The library under `webgpu.h`

`webgpu.h` is the C header of WebGPU, from
[webgpu-headers](https://github.com/webgpu-native/webgpu-headers). It maps the
JavaScript API almost 1 to 1. Only its core is stable. Each library adds extras
in its own header.

### Dawn

[Dawn](https://github.com/google/dawn) is the C++ library of Google that runs
WebGPU in Chrome.

- It draws through D3D12 on Windows, Metal on Apple, and Vulkan on Linux and
  Android.
- Its
  [support page](https://dawn.googlesource.com/dawn/+/refs/heads/main/docs/support.md)
  marks iOS 14+ as best effort and Android as work in progress, though Chrome
  ships WebGPU on Android with it. OpenGL ES 3.1 is in progress. D3D11 is not
  ready for production.
- A release is tagged every day, with no version number. Each one has ready
  builds for Windows, macOS and Linux, an Android package and an Apple
  xcframework.
- Building it from source takes CMake or GN, a C++20 compiler, Python 3 and Go.
- Its license is BSD style.

### wgpu-native

[wgpu-native](https://github.com/gfx-rs/wgpu-native) exposes wgpu through
`webgpu.h` as a C library.

- It draws through Vulkan, Metal, D3D12 and GL.
- It has ready builds for Windows, macOS, Linux, Android and iOS.
- It builds on wgpu-core 29, while wgpu is at 31.
- It does not implement the stable header yet.
- Its own header `wgpu.h` adds native features like mesh shaders, ray query
  and subgroups.

### Native implementation

The [native wrapper](https://github.com/hilen/gpu/tree/main/native) uses
the headers and static library from the selected release. The wrapper keeps
backend types out of the Hilen interface.

## Select a native WebGPU implementation at build time

The macOS Arm64 build selects Dawn by default. `gpu` owns adapter
and device creation, drawing and presentation. `window` supplies the native
window handle. The UI renderer and applications use the same Hilen `gpu` API
with either implementation. Keep native handles and graphics API calls behind
the `gpu` boundary. The browser build uses its existing WebGPU bridge.

### Build and API

Select Dawn or wgpu-native when building the native `gpu` library. Compile
against the selected implementation's headers and link only its libraries.
Keep the selection and exact dependency revision in the build inputs and
cache key. Report the implementation, revision, graphics API and adapter in
diagnostics. Consider runtime selection if a single executable needs to
offer both implementations.

Use `GPU_BACKEND=dawn` when building the macOS ARM64 archive. Set
`HILEN_GPU_DIAGNOSTICS=1` to print the backend and adapter when the device
becomes ready.

`gpu.request_surface` requests a ready surface on the calling thread.
Keep its window graphics result alive while drawing. The offscreen path
can request a device separately. Frame outcomes distinguish a presented
frame, resize, a hidden window and a retry. The native bitmap upload can
borrow pixels with their dimensions and row stride.

### Verify both implementations

Build the same consumers with each implementation. Run the existing
[shader test](../../tests/sources/graphics/render.hl),
[window surface test](../../tests/sources/graphics/surface.hl), and
[native pixel test](https://github.com/hilen/gpu/blob/main/tests/pixels.c).
Check pixel uploads and readback, resize, device loss and cleanup. Open a
real UI window and compare stable frames at 1× and 2×. Check live resize and
input. Build the verbatim Shopping app without Cargo or Rust installed.
Verify that the executable and its dependencies contain no Rust code.

Compare performance with the same Mac, shaders, scene, resolution, build
profile and presentation settings. For UI, use scrolling, live resize and
an idle window. For games, use a representative scene. Record CPU and GPU
frame times separately, along with slow frames and shader compilation
stalls. Use a profiler to locate any difference before changing the
application.

## How Hilen reaches `webgpu.h`

### Why not a direct binding

`webgpu.h` has 202 functions.

- 31 take a pointer to a C struct, every create call and the render pass among
  them.
- 30 take the struct `WGPUStringView` by value.
- 8 take a callback struct of 40 bytes by value and call back later.
- The structs mix field sizes, have padding, nest and hold arrays. 118
  `nextInChain` fields chain them.

[C imports](import-c.md) support plain records and callbacks. Nested
descriptors, pointer chains and callback structs passed by value still
need verification against `webgpu.h`. In the browser a direct binding means Emdawnwebgpu, the port of Dawn for
Emscripten. It is 2,218 lines of C++ and 2,813 lines of JavaScript that only
Emscripten builds, and its waits with a timeout need Asyncify. Hilen's
WebAssembly would have to link with Emscripten output.

### The flat wrapper

SQLite works from Hilen because its C API is flat: handles, numbers and C
strings. The wrapper gives `webgpu.h` that same shape.

- The wrapper stores the adapter and device returned by the native callbacks.
- Hilen code calls `device.ready?` to check whether initialization has finished.
- `surface.present_bgra` takes a byte array, width and height. The wrapper
  uploads the pixels to a texture and draws it with a full-screen triangle.

### In the browser

- The [browser adapter](../../std/web/gpu.c) calls the [page runtime](../../std/web/page.ts)
  over WebAssembly imports. The page owns the WebGPU devices and canvases.
- A handle is the index of a JavaScript object in a table.
- `main` runs in a worker. The page completes each device request and
  wakes the worker through shared memory. See the [rendering checks](graphics.md#3-render-and-recover).
- A window fills the page. `resize` returns an `Err`.
- No Emscripten and no C++ run in the browser.
- WebKit fails a pipeline when an override constant goes to an entry point that
  does not read it. Constants go only to the entry point that reads them.

### Costs

- Every new GPU feature needs 1 C function and 1 TypeScript function.
- A flat call takes fewer options than a WebGPU descriptor, so the wrapper sets
  defaults.
- Each draw goes through 1 more call. Its cost is not measured.

## Shaders

WGSL is the shader language of WebGPU, with a
[W3C spec](https://www.w3.org/TR/WGSL/). No graphics API reads it. Dawn
compiles it with its compiler Tint to HLSL, MSL, SPIR-V or GLSL, and the driver
of the platform compiles that again. So a shader can pass Tint and still fail
later, like the FXC error X3511 "unable to unroll loop" that bgfx met in Dawn.

- `webgpu.h` also takes SPIR-V on native, but the browser takes only WGSL.
- [Slang](https://github.com/shader-slang/slang) compiles to every API, but its
  README marks its Metal and WGSL output as experimental.

## Open questions

- How many users run Safari 26, or Firefox on Linux.
- Bug counts and crash rates of Dawn and wgpu.
- The speed cost of the flat wrapper per draw.

## Sources

- [WebGPU implementation status](https://github.com/gpuweb/gpuweb/wiki/Implementation-Status)
- [Android, Use Vulkan for graphics](https://developer.android.com/games/develop/vulkan/overview)
- [Khronos, From Portability to Conformance](https://khronos.org/blog/from-portability-to-conformance-a-new-chapter-for-layered-vulkan-on-apple)
- [ANGLE](https://github.com/google/angle)
- [What's New in WebGPU, Chrome 146](https://developer.chrome.com/blog/new-in-webgpu-146)
- [Dawn build guide](https://dawn.googlesource.com/dawn/+/refs/heads/main/docs/building.md)
- [Emdawnwebgpu](https://dawn.googlesource.com/dawn/+/refs/heads/main/src/emdawnwebgpu/pkg/README.md)
- [bgfx WebGPU backend](https://bkaradzic.github.io/posts/webgpu)
