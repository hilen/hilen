import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [root, engine = "chromium"] = process.argv.slice(2);
assert.equal(engine, "chromium", "camera checks require the Chromium simulated device");
const playwright = createRequire(import.meta.resolve("../../libraries/formats/package.json"))("playwright-core");
const browser = await playwright.chromium.launch({ channel: "chromium", args: ["--use-fake-device-for-media-stream", "--mute-audio"] });
const movie = join(root, "media/movie.mp4");
const folder = join(root, "media/target/web");

function observe() {
  const sources: { at: number; offset: number; duration: number; peak: number }[] = [];
  const contexts = new Set<AudioContext>();
  const streams: MediaStream[] = [];
  const urls = new Set<string>();
  const create = URL.createObjectURL, revoke = URL.revokeObjectURL;
  URL.createObjectURL = (blob) => {
    const url = create(blob);
    urls.add(url);
    return url;
  };
  URL.revokeObjectURL = (url) => { urls.delete(url); revoke(url); };
  const capture = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia = async (constraints) => {
    if (constraints?.audio || !constraints?.video) throw new Error("unexpected capture request");
    const stream = await capture(constraints).catch((error) => {
      console.log("camera " + error.name + " " + error.message);
      throw error;
    });
    streams.push(stream);
    stream.getVideoTracks()[0].addEventListener("ended", () => console.log("revoked"));
    return stream;
  };
  let ended = 0;
  const start = AudioBufferSourceNode.prototype.start;
  AudioBufferSourceNode.prototype.start = function (at, offset, duration) {
    contexts.add(this.context as AudioContext);
    const samples = this.buffer!.getChannelData(0);
    const peak = samples.reduce((max, value) => Math.max(max, Math.abs(value)), 0);
    sources.push({ at, offset, duration, peak });
    this.addEventListener("ended", () => {
      if (++ended === 2) console.log("sound ended");
    });
    start.call(this, at, offset, duration);
  };
  let seek: MediaSessionActionHandler | null = null;
  const action = navigator.mediaSession.setActionHandler.bind(navigator.mediaSession);
  navigator.mediaSession.setActionHandler = (name, handler) => {
    action(name, handler);
    if (name === "seekto") seek = handler;
  };
  Object.assign(window, {
    seek() {
      if (!seek || navigator.mediaSession.metadata?.title !== "Colors" || navigator.mediaSession.playbackState !== "playing") {
        throw new Error("missing browser controls");
      }
      seek({ action: "seekto", seekTime: 2 });
    },
    results() {
      return {
        sources, ended, urls: urls.size, contexts: [...contexts].map((context) => context.state),
        tracks: streams.flatMap((stream) => stream.getTracks().map((track) => track.readyState)),
        active: !!seek || navigator.mediaSession.metadata !== null,
      };
    },
  });
}

try {
  console.log(engine, browser.version());
  const page = await browser.newPage();
  const context = page.context();
  const origin = "http://localhost";
  const control = await context.newCDPSession(page);
  const { targetInfo } = await control.send("Target.getTargetInfo");
  const permission = (setting: "granted" | "denied") => control.send("Browser.setPermission", {
    permission: { name: "camera" }, setting, origin, browserContextId: targetInfo.browserContextId,
  });
  await permission("denied");
  page.setDefaultTimeout(20000);
  const errors: string[] = [];
  page.on("pageerror", (error: Error) => { console.error(error.message); errors.push(error.message); });
  page.on("console", (message) => {
    console.log(message.text());
    if (message.type() === "error") errors.push(message.text());
  });
  await page.addInitScript(observe);
  const headers = { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" };
  await page.route("http://localhost/**", (route) => {
    const file = new URL(route.request().url()).pathname.slice(1);
    if (!file) {
      const body = readFileSync(join(folder, "index.html"), "utf8").replace('"report":false', '"report":true');
      return route.fulfill({ headers, contentType: "text/html", body });
    }
    if (file === "page.js" || file === "media.wasm") return route.fulfill({ headers, path: join(folder, file) });
    return route.fulfill({ status: 204 });
  });
  const end = page.waitForRequest(/\/exit\/\d+$/, { timeout: 60000 });
  const line = (expected: string) => Promise.race([
    page.waitForEvent("console", (message) => message.text() === expected),
    end.then(() => { throw new Error("exited before " + expected); }),
  ]);
  const tap = () => page.mouse.click(100, 80);
  await Promise.all([line("invalid"), page.goto(origin)]);
  const [bad] = await Promise.all([page.waitForEvent("filechooser"), tap()]);
  await Promise.all([line("choose"), bad.setFiles({ name: "broken.mp4", mimeType: "video/mp4", buffer: Buffer.from("broken") })]);
  const [picker] = await Promise.all([page.waitForEvent("filechooser"), tap()]);
  await Promise.all([line("playing"), line("sound ended"), picker.setFiles(movie)]);
  await Promise.all([line("controls"), tap()]);
  await page.evaluate(() => window.seek());
  await Promise.all([line("denied"), tap()]);
  await permission("granted");
  await Promise.all([line("captured"), tap()]);
  await Promise.all([line("revoked"), permission("denied")]);
  await Promise.all([line("reopen"), tap()]);
  await permission("granted");
  await Promise.all([line("media"), tap()]);
  assert.equal(new URL((await end).url()).pathname, "/exit/0");
  assert.deepEqual(errors, []);
  const state = await page.evaluate(() => window.results());
  console.log(state);
  assert.equal(state.sources.length, 2);
  assert.ok(state.sources.every((part) => part.peak > 0.05 && Math.abs(part.duration - 0.2) < 0.001));
  assert.deepEqual(state.sources.map((part) => part.offset), [0.1, 1.5]);
  assert.ok(Math.abs(state.sources[1].at - state.sources[0].at - 0.2) < 0.001);
  assert.equal(state.ended, 2);
  assert.deepEqual(state.contexts, ["closed"]);
  assert.deepEqual(state.tracks, ["ended", "ended"]);
  assert.equal(state.urls, 0);
  assert.equal(state.active, false);
  assert.equal(await page.locator("canvas,video,input,textarea").count(), 0);
} finally {
  await browser.close();
}
