import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { serveProgram } from "./engine.ts";

const [root, engine = "chromium"] = process.argv.slice(2);
const playwright = createRequire(import.meta.resolve("../../libraries/formats/package.json"))("playwright-core");
const browser = await playwright[engine].launch();

async function check(name: string) {
  const folder = join(root, name, "target/web");
  const module = new WebAssembly.Module(readFileSync(join(folder, name + ".wasm")));
  const imports = WebAssembly.Module.imports(module);
  const calls = imports.filter((item) => item.module === "hilen_window").map((item) => item.name).sort();
  console.log(name, calls);
  assert.deepEqual(imports.filter((item) => !["env", "hilen", "wasi", "wasi_snapshot_preview1", "hilen_window"].includes(item.module)), []);
  if (name === "geometry") assert.deepEqual(calls, []);
  else assert.deepEqual(calls, ["control_released", "dimension", "drop", "key", "open", "pointer", "poll", "retain", "text", "text_input", "text_input_area"]);
  const page = await browser.newPage({ viewport: { width: 640, height: 480 }, deviceScaleFactor: 1.5 });
  await page.addInitScript(() => {
    const signals = new Set<AbortSignal>();
    const add = EventTarget.prototype.addEventListener;
    EventTarget.prototype.addEventListener = function (type, listener, options) {
      if (typeof options === "object" && options?.signal &&
          (this === window || this === document || this instanceof HTMLCanvasElement || this instanceof MediaQueryList)) {
        signals.add(options.signal);
      }
      add.call(this, type, listener, options);
    };
    Object.assign(window, { activeListeners: () => [...signals].filter((signal) => !signal.aborted).length });
  });
  const active = () => page.evaluate(() => (window as Window & { activeListeners(): number }).activeListeners());
  page.setDefaultTimeout(15000);
  const errors: string[] = [];
  page.on("pageerror", (error: Error) => errors.push(error.message));
  page.on("console", (message) => {
    console.log(message.text());
    if (message.type() === "error") errors.push(message.text());
  });
  const url = await serveProgram(page, folder, name);
  const line = (text: string) => page.waitForEvent("console", (message) => message.text() === text);
  const end = page.waitForRequest(/\/exit\/\d+$/);
  const ready = line(name === "geometry" ? "geometry" : "ready 640");
  await page.goto(url);
  await ready;
  if (name !== "geometry") {
    for (const width of [640, 680]) {
      const canvas = page.locator("canvas");
      assert.equal(await canvas.count(), 1);
      assert.equal(await active(), 1);
      assert.equal(await canvas.getAttribute("aria-label"), "Žalias");
      assert.equal(await canvas.getAttribute("width"), String(width * 1.5));
      await page.mouse.move(10, 10);
      await page.mouse.down();
      await page.mouse.move(100, 100);
      await page.mouse.up();
      await canvas.evaluate((element: HTMLCanvasElement) => {
        element.addEventListener("pointerdown", (event) => { element.dataset.pointer = String(event.pointerId); }, { once: true });
      });
      await page.mouse.down();
      const pointer = await canvas.getAttribute("data-pointer");
      assert.ok(pointer);
      await canvas.dispatchEvent("pointercancel", { pointerId: Number(pointer) });
      await page.mouse.up();
      await Promise.all([line("tap"), page.mouse.click(41, 53)]);
      await Promise.all([line("down"), page.keyboard.down("a")]);
      await page.keyboard.down("a");
      await Promise.all([line("up"), page.keyboard.up("a")]);
      await Promise.all([line("text"), page.keyboard.insertText("ą界")]);
      const done = name === "second" ? "offline" : "closed";
      await Promise.all([line(width === 640 ? "ready 680" : done), page.setViewportSize({ width: width + 40, height: 480 })]);
    }
  }
  assert.equal(new URL((await end).url()).pathname, "/exit/0");
  assert.equal(await page.locator("canvas").count(), 0);
  assert.equal(await active(), 0);
  assert.deepEqual(errors, []);
  await page.close();
}

try {
  console.log(engine, browser.version());
  for (const name of process.argv.slice(4)) await check(name);
} finally {
  await browser.close();
}
