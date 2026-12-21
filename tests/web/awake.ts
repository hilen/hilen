import assert from "node:assert/strict";
import { join } from "node:path";
import { engines, capabilities, serveProgram } from "./engine.ts";

const [root, engine = "chromium"] = process.argv.slice(2);
const browser = await engines[engine].launch({ timeout: 15000, channel: process.env.WEB_CHANNEL });

function observe(mode: string) {
  const calls: string[] = [];
  let current: WakeLockSentinel | undefined;
  const native = navigator.wakeLock;
  const request = async (type: WakeLockType) => {
    calls.push("request");
    if (mode === "denied") throw new DOMException("permission denied", "NotAllowedError");
    const lock = mode === "native" ? await native.request(type).catch((error) => {
      console.log("wake lock refusal " + error.name + ": " + error.message);
      throw error;
    }) : Object.assign(new EventTarget(), {
      type, released: false,
      async release() {
        if (this.released) return;
        this.released = true;
        this.dispatchEvent(new Event("release"));
      },
    });
    current = lock;
    lock.addEventListener("release", () => { calls.push("release"); console.log("lock released"); }, { once: true });
    if (mode === "cancel") window.dispatchEvent(new PageTransitionEvent("pagehide"));
    console.log("lock acquired");
    return lock;
  };
  Object.defineProperty(navigator, "wakeLock", { value: mode === "missing" || (mode === "native" && !native) ? undefined : { request } });
  Object.assign(window, {
    historyOfLocks: () => calls,
    revokeLock: () => current!.release(),
    hidePage(hidden: boolean) {
      Object.defineProperty(document, "hidden", { configurable: true, value: hidden });
      document.dispatchEvent(new Event("visibilitychange"));
    },
  });
}

async function check(mode: string) {
  const page = await browser.newPage();
  page.setDefaultTimeout(15000);
  await page.addInitScript(observe, mode);
  const errors: string[] = [];
  const output: string[] = [];
  page.on("pageerror", (error: Error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.text().startsWith("wake lock refusal")) console.log(message.text());
    if (message.type() === "error") errors.push(message.text());
    output.push(message.text());
  });
  const url = await serveProgram(page, join(root, "awake/target/web"), "awake", join(root, "panel/target/web/panel.wasm"));
  const line = (pattern: RegExp) => page.waitForEvent("console", (message) => pattern.test(message.text()));
  if (mode === "cancel") {
    await Promise.all([line(/^lock released$/), page.goto(url)]);
    assert.deepEqual(await page.evaluate(() => window.historyOfLocks()), ["request", "release"]);
    assert.equal(await page.locator("canvas").count(), 0);
    assert.deepEqual(errors, []);
    console.log("ok late wake lock released after close");
    await page.close();
    return;
  }
  async function cycle(open: () => Promise<unknown>) {
    const end = page.waitForRequest(/\/exit\/\d+$/);
    const [status] = await Promise.all([line(/^(held|unavailable)$/), open()]);
    if (status.text() === "held") {
      assert.ok(mode !== "missing" && mode !== "denied");
      if (mode === "lifecycle") {
        await Promise.all([line(/^lock released$/), page.evaluate(() => window.hidePage(true))]);
        await Promise.all([line(/^lock acquired$/), page.evaluate(() => window.hidePage(false))]);
        await page.evaluate(() => window.revokeLock());
      }
      await page.mouse.click(40, 50);
    } else assert.notEqual(mode, "lifecycle");
    assert.equal(new URL((await end).url()).pathname, "/exit/0");
    assert.equal(await page.locator("canvas").count(), 0);
    assert.deepEqual(errors, []);
    const calls = await page.evaluate(() => window.historyOfLocks());
    console.log(engine, mode, status.text(), calls);
    if (mode === "missing") assert.deepEqual(calls, []);
    if (mode === "denied") assert.deepEqual(calls, ["request"]);
    if (mode === "lifecycle") {
      assert.deepEqual(calls, ["request", "release", "request", "release", "request", "release"]);
      assert.ok(output.includes("revoked"));
    }
    if (mode === "native" && status.text() === "held") assert.deepEqual(calls, ["request", "release", "request", "release"]);
  }
  await cycle(() => page.goto(url));
  if (mode === "lifecycle") await cycle(() => page.reload());
  if (mode === "denied") {
    const end = page.waitForRequest(/\/exit\/\d+$/);
    await Promise.all([line(/^panel$/), page.evaluate(async () => {
      const settings = document.getElementById("hilen")!;
      settings.textContent = JSON.stringify({ file: "second.wasm", words: ["panel"], report: true });
      await import("/page.js?second");
    })]);
    assert.equal(new URL((await end).url()).pathname, "/exit/0");
    assert.deepEqual(await page.evaluate(() => window.historyOfLocks()), ["request"]);
    assert.equal(await page.locator("canvas,textarea").count(), 0);
    assert.deepEqual(errors, []);
    console.log("ok second app after denial");
  }
  await page.close();
}

try {
  await capabilities(browser, engine);
  for (const mode of ["missing", "denied", "cancel", "lifecycle", "native"]) await check(mode);
} finally {
  await browser.close();
}
