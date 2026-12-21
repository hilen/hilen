import { capabilities, serveProgram } from "./engine.ts";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { join } from "node:path";

const [root, engine = "chromium", ...apps] = process.argv.slice(2);
const playwright = createRequire(import.meta.resolve("../../libraries/formats/package.json"))("playwright-core");
const browser = await playwright[engine].launch(engine === "chromium" ? {
  args: ["--enable-unsafe-webgpu", "--use-webgpu-adapter=swiftshader", "--enable-unsafe-swiftshader",
    "--use-angle=swiftshader", "--enable-features=Vulkan", "--use-vulkan=swiftshader", "--disable-vulkan-surface"],
} : {});

function observe(name: string) {
  if (name === "access") {
    let attempts = 0;
    Object.defineProperty(navigator, "clipboard", { value: {
      async writeText(value: string) {
        attempts++;
        if (attempts === 2) throw new DOMException("refused", "NotAllowedError");
        console.log("copy " + attempts + " " + value);
      },
      async write(items: ClipboardItem[]) {
        const blob = await items[0].getType("image/png");
        const image = await createImageBitmap(blob);
        const c = new OffscreenCanvas(image.width, image.height).getContext("2d")!;
        c.drawImage(image, 0, 0);
        image.close();
        console.log("image " + c.getImageData(0, 0, 2, 1).data.join());
      },
    } });
  }
  const urls = new Set<string>();
  const create = URL.createObjectURL, revoke = URL.revokeObjectURL;
  URL.createObjectURL = (blob) => {
    const url = create(blob);
    urls.add(url);
    return url;
  };
  URL.revokeObjectURL = (url) => { urls.delete(url); revoke(url); };
  let textPixels = 0;
  const painted: { text: string; direction: string; pixels: number; font: string }[] = [];
  let readback: Promise<number[]> | undefined;
  if (name === "typing") {
    const prototype = OffscreenCanvasRenderingContext2D.prototype;
    const paint = prototype.fillText;
    prototype.fillText = function (text, x, y, limit) {
      if (this.canvas.width !== 480) return paint.call(this, text, x, y, limit);
      const pixels = () => this.getImageData(0, 0, 480, 64).data;
      const before = pixels();
      paint.call(this, text, x, y, limit);
      const after = pixels();
      let changed = 0;
      for (let i = 0; i < before.length; i += 4) if (before[i] !== after[i]) changed++;
      painted.push({ text, direction: this.direction, pixels: changed, font: this.font });
    };
  } else if (name === "panel") {
    const prototype = OffscreenCanvasRenderingContext2D.prototype;
    const paint = prototype.fillText;
    prototype.fillText = function (text, x, y, limit) {
      if (text !== "green") return paint.call(this, text, x, y, limit);
      const region = () => this.getImageData(16, 16, 184, 44).data;
      const before = region();
      paint.call(this, text, x, y, limit);
      const after = region();
      for (let i = 0; i < before.length; i += 4) {
        if (before[i] !== after[i] || before[i + 1] !== after[i + 1] || before[i + 2] !== after[i + 2]) textPixels++;
      }
    };
  } else if (name === "frames") {
    const request = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = async function (options) {
      const device = await request.call(this, options);
      console.log("adapter " + this.info.architecture);
      const write = device.queue.writeTexture.bind(device.queue);
      device.queue.writeTexture = (target, pixels, layout, size) => {
        write(target, pixels, layout, size);
        readback = (async () => {
          const output = device.createBuffer({ size: 64 * 256, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
          try {
            const encoder = device.createCommandEncoder();
            encoder.copyTextureToBuffer({ texture: target.texture }, { buffer: output, bytesPerRow: 256 }, [64, 64]);
            device.queue.submit([encoder.finish()]);
            await output.mapAsync(GPUMapMode.READ);
            const bytes = new Uint8Array(output.getMappedRange());
            const at = (16 * 64 + 16) * 4;
            return [...bytes.slice(0, 4), ...bytes.slice(at, at + 4)];
          } finally {
            output.unmap();
            output.destroy();
          }
        })();
      };
      return device;
    };
  }
  Object.assign(window, { viewResult: async () => ({ textPixels, urls: urls.size, pixels: await readback, painted }) });
}

async function access(page, end, url: string) {
  const line = (expected: string) => Promise.race([
    page.waitForEvent("console", (message) => message.text() === expected),
    end.then(() => { throw new Error("exited before " + expected); }),
  ]);
  const clipboard = (action: string) => page.locator("textarea").evaluate(async (editor: HTMLTextAreaElement, kind: string) => {
    const data = new DataTransfer();
    if (kind === "image") {
      const canvas = new OffscreenCanvas(2, 1);
      const c = canvas.getContext("2d")!;
      c.fillStyle = "red";
      c.fillRect(0, 0, 1, 1);
      c.fillStyle = "blue";
      c.fillRect(1, 0, 1, 1);
      data.items.add(new File([await canvas.convertToBlob()], "colors.png", { type: "image/png" }));
    } else data.setData("text/plain", "Žalia 日本");
    const event = new ClipboardEvent(kind === "image" ? "paste" : kind, { clipboardData: data, cancelable: true });
    if (event.clipboardData !== data) Object.defineProperty(event, "clipboardData", { value: data });
    if (editor.dispatchEvent(event)) throw new Error("clipboard event was not handled");
  }, action);
  const select = async (x: number) => {
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), page.mouse.click(x, 80)]);
    return chooser;
  };
  await Promise.all([line("ready"), page.goto(url)]);
  await Promise.all([line("pasted"), clipboard("paste")]);
  await Promise.all([line("copy 1 Žalia 日本"), clipboard("copy")]);
  await Promise.all([line("cut refused"), clipboard("cut")]);
  await Promise.all([line("copy 3 Žalia 日本"), line("cut"), clipboard("cut")]);
  await Promise.all([line("image 255,0,0,255,0,0,255,255"), line("choose"), clipboard("image")]);
  const cancel = await select(100);
  await Promise.all([line("cancelled"), cancel.setFiles([])]);
  const file = await select(180);
  await Promise.all([line("selected"), file.setFiles({ name: "žodis.bin", mimeType: "application/octet-stream", buffer: Buffer.from([0, 1, 255, 7, 42]) })]);
  await page.locator("canvas").evaluate((canvas: HTMLCanvasElement) => {
    const data = new DataTransfer();
    for (const value of ["Åβ", ""]) data.items.add(new File([value], "same.txt"));
    canvas.dispatchEvent(new DragEvent("drop", { dataTransfer: data, cancelable: true }));
  });
}

async function typing(page, end, url: string) {
  const line = (expected: string) => Promise.race([
    page.waitForEvent("console", (message) => message.text() === expected),
    end.then(() => { throw new Error("exited before " + expected); }),
  ]);
  await Promise.all([line("ready"), page.goto(url)]);
  const editor = page.locator("textarea");
  assert.equal(await editor.count(), 1);
  await Promise.all([line("text A"), page.keyboard.press("Shift+KeyA")]);
  await Promise.all([line("text A字"), page.keyboard.insertText("字")]);
  await Promise.all([line("text A"), page.keyboard.press("Backspace")]);
  if (engine === "chromium") {
    const session = await page.context().newCDPSession(page);
    const stroke = { code: "KeyZ", key: "Ž", modifiers: 8 };
    await Promise.all([line("text AŽ"), session.send("Input.dispatchKeyEvent", { type: "keyDown", ...stroke, text: "Ž" })]);
    await session.send("Input.dispatchKeyEvent", { type: "keyUp", ...stroke });
    await Promise.all([line("text AŽé"), page.keyboard.insertText("é")]);
    const compose = (text: string) => session.send("Input.imeSetComposition", {
      text, selectionStart: text.length, selectionEnd: text.length,
    });
    await compose("未");
    await compose("");
    await editor.evaluate((input: HTMLTextAreaElement) => {
      input.dispatchEvent(new CompositionEvent("compositionstart"));
      input.value = "中";
      input.blur();
      input.dispatchEvent(new CompositionEvent("compositionend", { data: "中" }));
      input.focus();
    });
    await compose("に");
    await compose("にほん");
    await Promise.all([line("text AŽé日本語"), session.send("Input.insertText", { text: "日本語" })]);
    await session.detach();
  } else {
    await Promise.all([line("text AŽ"), page.keyboard.insertText("Ž")]);
    await Promise.all([line("text AŽé"), page.keyboard.insertText("é")]);
    await Promise.all([line("text AŽé日本語"), page.keyboard.insertText("日本語")]);
  }
  await Promise.all([line("text AŽé日本語שלום"), page.keyboard.insertText("שלום")]);
  await page.keyboard.press("Shift+Digit1");
}

async function compareDrawing(page, output: string[]) {
  const names = ["paths", "gradients", "layers", "shadow", "blur", "crop", "letters"];
  const compare = process.platform === "darwin" && process.arch === "arm64";
  const native = compare ? execFileSync(join(root, "drawing/target/drawing"), { encoding: "utf8", timeout: 20000 }).trim().split("\n") : [];
  if (compare) assert.deepEqual(native.map((line) => line.split(" ")[0]), names);
  else console.log("macOS arm64 reference unavailable, checking browser pixels only");
  const results = await page.evaluate(async ([desktop, web, scenes]: string[][]) => {
    async function pixels(line: string) {
      const source = new Image();
      source.src = "data:image/png;base64," + line.split(" ")[1];
      await source.decode();
      if (source.width !== 128 || source.height !== 128) throw new Error("unexpected drawing size");
      const c = new OffscreenCanvas(128, 128).getContext("2d")!;
      c.drawImage(source, 0, 0);
      return c.getImageData(0, 0, 128, 128).data;
    }
    return Promise.all(scenes.map(async (name, scene) => {
      const other = web.find((item) => item.startsWith(name + " "));
      if (!other) throw new Error("missing browser drawing " + name);
      const b = await pixels(other);
      const a = desktop.length ? await pixels(desktop[scene]) : undefined;
      const samples = a ? [a, b] : [b];
      if (name === "letters") {
        const coverage = samples.map((data) => {
          let red = 0, blue = 0;
          for (let i = 0; i < data.length; i += 4) {
            if (data[i] > data[i + 2] + 30 && i / 4 % 128 < 64) red++;
            if (data[i + 2] > data[i] + 30 && i / 4 % 128 >= 64) blue++;
          }
          if (red < 100 || blue < 100 || red + blue > 4000) throw new Error("gradient text coverage " + red + " " + blue);
          return { red, blue };
        });
        return { name, coverage };
      }
      for (const data of samples) {
        const check = (x: number, y: number, expected: number[], tolerance = 0) => {
          const pixel = data.slice((y * 128 + x) * 4, (y * 128 + x) * 4 + 4);
          if (pixel[3] !== 255 || expected.some((v, i) => Math.abs(v - pixel[i]) > tolerance)) {
            throw new Error(name + " at " + x + "," + y + " got " + pixel);
          }
        };
        if (name === "paths") {
          check(32, 32, [255, 255, 255]);
          check(32, 12, [255, 0, 0]);
          check(96, 32, [0, 0, 255]);
          check(32, 100, [0, 0, 255]);
        } else if (name === "gradients") {
          check(32, 24, [0, 255, 0], 5);
          check(96, 32, [255, 0, 0], 7);
          check(96, 80, [128, 0, 128], 4);
        } else if (name === "layers") {
          check(10, 32, [0, 255, 0]);
          check(40, 100, [128, 128, 255], 2);
          check(60, 100, [255, 255, 255]);
        } else if (name === "shadow") {
          check(64, 64, [255, 255, 255]);
          check(64, 96, [148, 148, 148], 5);
        } else if (name === "blur") {
          check(64, 64, [0, 0, 0], 1);
          check(32, 64, [120, 120, 120], 10);
        } else if (name === "crop") {
          check(8, 24, [255, 0, 0]);
          check(48, 24, [0, 0, 255]);
          check(120, 24, [255, 0, 0]);
          check(8, 80, [255, 0, 0]);
          check(64, 80, [0, 255, 0]);
          check(8, 112, [0, 0, 255]);
        }
      }
      if (!a) return { name };
      let total = 0, worst = 0, index = 0, over = 0;
      for (let i = 0; i < a.length; i += 4) {
        let delta = 0;
        for (let j = 0; j < 4; j++) delta = Math.max(delta, Math.abs(a[i + j] - b[i + j]));
        if (name === "crop" && i >= 64 * 128 * 4 && delta) throw new Error("nearest-neighbor image cut differs");
        if (delta > worst) {
          worst = delta;
          index = i;
        }
        total += delta;
        if (delta > 16) over++;
      }
      return { name, mean: total / 16384, worst, over, x: index / 4 % 128, y: index >> 9,
        native: a.slice(index, index + 4).join(), web: b.slice(index, index + 4).join() };
    }));
  }, [native, output, names]);
  console.dir(results, { depth: null });
  for (const result of results) {
    if (result.mean === undefined) continue;
    assert.ok(result.mean < 2, result.name);
    if (result.name === "crop") assert.ok(result.worst <= 1);
    else if (result.name === "gradients" || result.name === "blur") assert.ok(result.worst <= 10);
    // Edge coverage differs between Core Graphics and Canvas 2D.
    else assert.ok(result.over <= 0.03 * 128 * 128, result.name);
  }
}

async function check(name: string) {
  const folder = join(root, name, "target/web");
  const module = new WebAssembly.Module(readFileSync(join(folder, name + ".wasm")));
  const imports = WebAssembly.Module.imports(module);
  assert.ok(imports.some((entry) => entry.module === "hilen_ui"));
  assert.equal(imports.some((entry) => entry.module === "hilen_gpu"), name === "frames");
  const page = await browser.newPage();
  page.setDefaultTimeout(20000);
  const errors: string[] = [];
  const output: string[] = [];
  page.on("pageerror", (error: Error) => { console.error(error.message); errors.push(error.message); });
  page.on("console", (message) => {
    if (!message.text().includes("iVBOR")) console.log(message.text());
    if (message.type() === "error") errors.push(message.text());
    else output.push(message.text());
  });
  await page.addInitScript(observe, name);
  const url = await serveProgram(page, folder, name);
  const end = page.waitForRequest(/\/exit\/\d+$/);
  if (name === "access") await access(page, end, url);
  else if (name === "typing") await typing(page, end, url);
  else await page.goto(url);
  assert.equal(new URL((await end).url()).pathname, "/exit/0");
  assert.deepEqual(errors, []);
  if (name === "drawing") await compareDrawing(page, output);
  else assert.ok(output.includes(name));
  const result = await page.evaluate(() => window.viewResult());
  console.log(result);
  assert.equal(result.urls, 0);
  if (name === "panel") assert.ok(result.textPixels > 20);
  else if (name === "access") assert.equal(await page.locator("input,textarea,canvas").count(), 0);
  else if (name === "typing") {
    assert.deepEqual(output.filter((line) => line.startsWith("text ")), ["text A", "text A字", "text A", "text AŽ", "text AŽé", "text AŽé日本語",
      "text AŽé日本語שלום", "text AŽé日本語שלום!"]);
    assert.ok(result.painted.some((item) => item.text === "שלום עולם" && item.direction === "rtl" && item.pixels > 100));
    assert.ok(result.painted.some((item) => item.text === "Ážuolas" && item.pixels > 100));
    assert.ok(result.painted.some((item) => item.text === "iiiiiii" && item.pixels > 20));
    assert.equal(await page.locator("textarea,canvas").count(), 0);
    assert.equal(await page.evaluate(() => document.fonts.size), 0);
  }
  else if (name === "frames") assert.deepEqual(result.pixels, [255, 0, 0, 255, 0, 0, 255, 255]);
  await page.close();
}

try {
  console.log(engine, browser.version());
  const support = await capabilities(browser, engine);
  for (const app of apps.length ? apps : ["panel", "frames"]) {
    if (app === "frames" && !support.adapter && engine !== "chromium") {
      console.log("frames not run, no WebGPU adapter");
    } else await check(app);
  }
} finally {
  await browser.close();
}
