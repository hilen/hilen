import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { capabilities, serveProgram } from "./engine.ts";

const [engine, folder] = process.argv.slice(2);
const playwright = createRequire(import.meta.resolve("../../libraries/formats/package.json"))("playwright-core");
const module = new WebAssembly.Module(readFileSync(join(folder, "render.wasm")));
assert.deepEqual(WebAssembly.Module.imports(module).filter((entry) => entry.module === "hilen_gpu").map((entry) => entry.name).sort(),
  ["draw", "drop", "offscreen", "pipeline", "pipeline_drop", "present_bgra", "ready", "request", "surface", "surface_drop"]);
const browser = await playwright[engine].launch(engine === "chromium" ? {
  args: ["--enable-unsafe-webgpu", "--use-webgpu-adapter=swiftshader", "--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--enable-features=Vulkan", "--use-vulkan=swiftshader", "--disable-vulkan-surface"],
} : {});

function observe(mode: string) {
  if (mode === "unavailable") {
    Object.defineProperty(navigator, "gpu", { value: undefined });
    return;
  }
  if (mode === "refused") {
    navigator.gpu.requestAdapter = async () => null;
    return;
  }
  const devices: GPUDevice[] = [];
  const frames: Promise<string>[] = [];
  const submit = GPUQueue.prototype.submit;
  const read = async (device: GPUDevice, texture: GPUTexture, upload: boolean) => {
    const { width, height } = texture;
    const stride = Math.ceil(width / 64) * 256;
    const buffer = device.createBuffer({ size: stride * height, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
    try {
      const encoder = device.createCommandEncoder();
      encoder.copyTextureToBuffer({ texture }, { buffer, bytesPerRow: stride }, [width, height]);
      submit.call(device.queue, [encoder.finish()]);
      await buffer.mapAsync(GPUMapMode.READ);
      const data = new Uint8Array(buffer.getMappedRange());
      if (upload) {
        for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
          const i = y * width + x;
          const values = [i % 251, Math.floor(i / 17) % 256, (i * 43) % 256, 255 - i % 127];
          if (values.some((value, channel) => value !== data[y * stride + x * 4 + channel])) throw new Error("upload mismatch at " + i);
        }
        return "upload " + width + "x" + height;
      }
      const at = Math.floor(height / 2) * stride + Math.floor(width / 2) * 4;
      const center = data.slice(at, at + 4);
      const corner = data.slice(0, 4);
      if (corner.join() !== "13,5,3,255" || center[0] <= 140 || center[1] <= 140 || center[2] <= 100 || center[3] !== 255) {
        throw new Error("wrong triangle " + center + " corner " + corner);
      }
      console.log("center bgra " + center + " corner " + corner);
      return "triangle " + width + "x" + height;
    } finally {
      buffer.unmap();
      buffer.destroy();
    }
  };
  const request = GPUAdapter.prototype.requestDevice;
  const live = new Set<GPUDevice>();
  const textures = new Set<GPUTexture>();
  const contexts = new Set<GPUCanvasContext>();
  const cancelled = mode === "cancel" || mode === "close-frame";
  const configure = GPUCanvasContext.prototype.configure;
  const unconfigure = GPUCanvasContext.prototype.unconfigure;
  GPUCanvasContext.prototype.configure = function (options) {
    if (mode === "format") throw new Error("unsupported surface format");
    configure.call(this, options);
    contexts.add(this);
  };
  GPUCanvasContext.prototype.unconfigure = function () {
    unconfigure.call(this);
    contexts.delete(this);
  };
  GPUAdapter.prototype.requestDevice = async function (options) {
    if (mode === "denied") throw new Error("device request rejected");
    console.log("adapter " + this.info.vendor + " " + this.info.architecture + " fallback " + this.info.isFallbackAdapter);
    const device = await request.call(this, options);
    devices.push(device);
    live.add(device);
    const destroy = device.destroy.bind(device);
    device.destroy = () => {
      live.delete(device);
      destroy();
      if (cancelled && live.size === 0) console.log("cancelled and released");
    };
    if (mode === "cancel") window.dispatchEvent(new PageTransitionEvent("pagehide"));
    const create = device.createTexture.bind(device);
    device.createTexture = (options) => {
      const texture = create(options);
      textures.add(texture);
      const drop = texture.destroy.bind(texture);
      texture.destroy = () => { textures.delete(texture); drop(); };
      return texture;
    };
    const write = device.queue.writeTexture.bind(device.queue);
    device.queue.writeTexture = (target, bytes, layout, size) => {
      write(target, bytes, layout, size);
      if (mode === "upload-loss") device.destroy();
      else if (mode === "render") frames.push(read(device, target.texture, true));
    };
    device.queue.submit = (commands) => {
      submit.call(device.queue, commands);
      if (mode === "close-frame" && contexts.size) window.dispatchEvent(new PageTransitionEvent("pagehide"));
      if (mode === "draw-loss") device.destroy();
      else if (mode === "render") frames.push(read(device, last, false));
    };
    return device;
  };
  let last: GPUTexture;
  const view = GPUTexture.prototype.createView;
  GPUTexture.prototype.createView = function (options) {
    last = this;
    return view.call(this, options);
  };
  Object.assign(window, {
    async lose() {
      await Promise.all(frames);
      devices[0].destroy();
      await devices[0].lost;
    },
    async result() {
      return { frames: await Promise.all(frames), live: live.size, textures: textures.size, contexts: contexts.size };
    },
  });
}

async function run(mode: string) {
  const page = await browser.newPage({ viewport: { width: 320, height: 240 } });
  page.setDefaultTimeout(20000);
  const errors: string[] = [];
  const lines: string[] = [];
  page.on("pageerror", (error: Error) => { errors.push(error.message); console.error(error.message); });
  page.on("console", (message) => {
    console.log(message.text());
    lines.push(message.text());
    if (message.type() === "error") errors.push(message.text());
  });
  if (!mode.startsWith("native-")) await page.addInitScript(observe, mode);
  const url = await serveProgram(page, folder, "render");
  if (mode === "cancel" || mode === "close-frame") {
    await Promise.all([page.waitForEvent("console", (message) => message.text() === "cancelled and released"), page.goto(url)]);
    assert.deepEqual(await page.evaluate(() => window.result()), { frames: [], live: 0, textures: 0, contexts: 0 });
    assert.equal(await page.locator("canvas").count(), 0);
    assert.deepEqual(errors, []);
    await page.close();
    return;
  }
  const end = page.waitForRequest(/\/exit\/\d+$/);
  const line = (expected: string) => Promise.race([
    page.waitForEvent("console", (message) => message.text() === expected),
    end.then(() => { throw new Error("exited before " + expected); }),
  ]);
  if (mode === "render") {
    await Promise.all([line("presented"), page.goto(url)]);
    await Promise.all([line("resized"), page.setViewportSize({ width: 333, height: 211 })]);
    const hide = (hidden: boolean) => page.locator("canvas").evaluate((canvas: HTMLCanvasElement, value: boolean) => {
      canvas.hidden = value;
    }, hidden);
    await Promise.all([line("hidden"), hide(true)]);
    await Promise.all([line("restored"), hide(false)]);
    await page.evaluate(() => window.lose());
    await page.mouse.click(41, 53);
  } else await page.goto(url);
  assert.equal(new URL((await end).url()).pathname, "/exit/0");
  if (mode === "render") {
    const result = await page.evaluate(() => window.result());
    console.log(result);
    assert.deepEqual(result, { frames: ["triangle 256x256", "upload 256x256", "upload 67x19", "triangle 320x240",
      "triangle 333x211", "triangle 333x211", "triangle 256x256"], live: 0, textures: 0, contexts: 0 });
    assert.ok(lines.includes("recovered"));
  } else if (mode.endsWith("-loss")) {
    assert.ok(lines.some((line) => line.startsWith("device lost:")));
  } else {
    const expected = { unavailable: "WebGPU is unavailable", refused: "no WebGPU adapter",
      denied: "device request rejected", format: "unsupported surface format" };
    assert.ok(lines.includes(expected[mode.replace(/^native-/, "")]));
  }
  assert.equal(await page.locator("canvas").count(), 0);
  if (["format", "draw-loss", "upload-loss"].includes(mode)) {
    assert.deepEqual(await page.evaluate(() => window.result()), { frames: [], live: 0, textures: 0, contexts: 0 });
  }
  assert.deepEqual(errors, []);
  await page.close();
}

try {
  const support = await capabilities(browser, engine);
  const modes = ["unavailable", "refused", "denied", "cancel", "close-frame", "format", "draw-loss", "upload-loss", "render"];
  if (!support.adapter && engine !== "chromium") {
    console.log("rendering not run, no WebGPU adapter");
    await run(support.gpu ? "native-refused" : "native-unavailable");
  } else for (const mode of modes) {
    console.log(mode);
    await run(mode);
  }
} finally {
  await browser.close();
}
