import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";

const [hl = "hl", browser = "chromium"] = process.argv.slice(2);
mkdirSync("target", { recursive: true });
const root = mkdtempSync("target/portable-web-");
const libraries = ["measure", "pipeline", "service", "log"];
const hashes = new Map<string, string>();
const digest = (path: string) => createHash("sha256").update(readFileSync(path)).digest("hex");

function librarySources(name: string) {
  const folder = join(root, name);
  const source = name === "log" ? "libraries/log" : join("tests/sources", name);
  mkdirSync(folder, { recursive: true });
  for (const file of ["hilen.toml", "export.hl", name + ".hl"]) {
    copyFileSync(join(source, file), join(folder, file));
  }
  return folder;
}

function buildLibrary(name: string) {
  const folder = librarySources(name);
  execFileSync(hl, ["-O2", folder], { stdio: "inherit" });
  const objects = join(folder, "target/.c", name);
  const files = readdirSync(objects).filter((file) => file.startsWith("object-"));
  assert.equal(files.length, 1);
  const object = join(objects, files[0], "wasm32.o");
  assert.deepEqual(readFileSync(object).subarray(0, 8), Buffer.from("0061736d01000000", "hex"));
  hashes.set(name, digest(object));
  for (const file of readdirSync(folder)) {
    if (file !== name + ".hllib") rmSync(join(folder, file), { recursive: true });
  }
}

function application(name: string, imports: string[]) {
  const folder = join(root, name);
  mkdirSync(folder);
  for (const file of ["main.hl", "expected.txt"]) {
    copyFileSync(join("tests/web/portable", name, file), join(folder, file));
  }
  if (name === "checks") copyFileSync("tests/sources/portable/boundaries.hl", join(folder, "boundaries.hl"));
  const dependencies = imports.map((key) => key + ' = { lib = "../' + key + '/' + key + '.hllib" }');
  writeFileSync(join(folder, "hilen.toml"), [
    "[package]", 'name = "' + name + '"', "[dependencies]", ...dependencies,
    "[profile.debug]", "opt-level = 2", 'flags = ["-include", "tests/web/portable/live.h"]', "",
  ].join("\n"));
  return { folder, imports };
}

function graphics(mode: "window" | "gpu" | "views" | "media") {
  const views = mode === "views" || mode === "media";
  const render = mode === "gpu";
  const registry = resolve(root, "registry");
  const env = { ...process.env, HILEN_REGISTRY: registry, XDG_CACHE_HOME: resolve(root, "cache") };
  const compile = (...args: string[]) => execFileSync(hl, args, { env, stdio: "inherit", timeout: 180000 });
  const packages: Record<string, string> = { window: "0.3.0" };
  if (!render) packages.gm = "0.2.0";
  if (render || views) packages.gpu = "0.3.0";
  if (views) packages.ui = "0.2.0";
  const objects = new Map<string, Buffer>();
  for (const [key, version] of Object.entries(packages)) {
    if (key === "ui") {
      const source = join(root, "ui");
      mkdirSync(source);
      for (const file of ["src", "native", "icons", "export.hl"]) cpSync(join("../ui", file), join(source, file), { recursive: true });
      writeFileSync(join(source, "hilen.toml"), readFileSync("../ui/hilen.toml", "utf8").replace(/^gm = .*$/m, `gm = "${packages.gm}"`));
      compile("publish", "--binary-only", source);
      rmSync(source, { recursive: true });
    } else compile("publish", "--binary-only", key === "gm" ? "../libs/gm" : "../" + key);
    const path = join(registry, key, version, "universal.hllib");
    const archive = readFileSync(path);
    const field = archive.lastIndexOf(Buffer.from("\x06\0\0\0\0\0\0\0wasm32"));
    assert.ok(field > 0);
    const start = field + 22;
    objects.set(key, archive.subarray(start, start + Number(archive.readBigUInt64LE(start - 8))));
    hashes.set(key, digest(path));
  }
  const apps: Record<string, string[]> = mode === "media" ? { media: Object.keys(packages) }
    : views ? { panel: Object.keys(packages), frames: Object.keys(packages) }
    : render ? { render: ["window", "gpu"] } : { geometry: ["gm"], tap: ["window"], second: ["window"] };
  if (mode === "views") {
    apps.awake = Object.keys(packages);
    apps.drawing = Object.keys(packages);
    apps.typing = Object.keys(packages);
    apps.access = Object.keys(packages);
  }
  for (const [name, keys] of Object.entries(apps)) {
    const folder = join(root, name);
    mkdirSync(folder);
    const source = views || name === "geometry" ? "tests/sources/graphics/" + name + ".hl" : render ? "tests/web/gpu.hl" : "tests/web/window.hl";
    copyFileSync(source, join(folder, "main.hl"));
    if (render) copyFileSync("../gpu/examples/triangle/triangle.wgsl", join(folder, "triangle.wgsl"));
    if (name === "typing") {
      for (const font of ["Roboto.ttf", "NotoSansThai.ttf", "DroidSansMono.ttf"]) {
        copyFileSync(join("../ui/tests/ui", font), join(folder, font));
      }
    }
    if (name === "media") {
      execFileSync("ffmpeg", ["-loglevel", "error", "-i", "../ui/tests/ui/video/av1.mp4", "-f", "lavfi",
        "-i", "sine=frequency=440:sample_rate=48000:duration=4", "-c:v", "copy", "-bsf:v",
        "av1_metadata=color_primaries=1:transfer_characteristics=1:matrix_coefficients=1",
        "-c:a", "libopus", "-movflags", "+faststart", join(folder, "movie.mp4")], { stdio: "inherit", timeout: 30000 });
    }
    const dependencies = keys.map((key) => `${key} = "${packages[key]}"`).join("\n");
    writeFileSync(join(folder, "hilen.toml"), `[package]\nname = "${name}"\n[dependencies]\n${dependencies}\n`);
    compile("build", "--target", "web", folder);
    if (name === "drawing" && process.platform === "darwin" && process.arch === "arm64") {
      compile("-L" + resolve("target/graphics-macos-arm64"), folder);
    }
    for (const key of keys) assert.ok(readFileSync(join(folder, "hilen.lock"), "utf8").includes(key + "/" + packages[key]));
  }
  renameSync(registry, join(root, "offline"));
  if (mode === "window") {
    const source = join(root, "second/main.hl");
    writeFileSync(source, readFileSync(source, "utf8").replace('print("closed")', 'print("offline")'));
    compile("build", "--target", "web", join(root, "second"));
  }
  for (const [name, keys] of Object.entries(apps)) {
    const cache = join(root, name, "target/.web/.c", name);
    const builds = readdirSync(cache).filter((file) => /^-?\d+$/.test(file));
    assert.ok(builds.length > 0);
    for (const key of keys) {
      for (const build of builds) {
        assert.deepEqual(readFileSync(join(cache, build, key + ".o")), objects.get(key));
      }
      assert.equal(digest(join(root, "offline", key, packages[key], "universal.hllib")), hashes.get(key));
      console.log(name, key, hashes.get(key), "original WebAssembly object");
    }
  }
  if (mode === "views") execFileSync(process.execPath, ["tests/web/awake.ts", root, browser], { stdio: "inherit" });
  const args = render ? ["tests/web/gpu.ts", browser, join(root, "render/target/web")]
    : ["tests/web/" + mode + ".ts", root, browser, ...Object.keys(apps).filter((name) => name !== "awake")];
  execFileSync(process.execPath, args, { stdio: "inherit" });
}

function portable() {
  for (const name of libraries) buildLibrary(name);
  const apps = [application("checks", libraries.slice(0, 3)), application("events", libraries)];
  const native = execFileSync(hl, ["run", "-O2", apps[0].folder], { encoding: "utf8" });
  assert.match(native, /2048 tasks, 64 cancellations/);
  execFileSync(process.execPath, ["tests/web/browser.ts", hl, browser, ...apps.map((app) => app.folder)], { stdio: "inherit" });
  for (const { folder, imports } of apps) {
    const name = basename(folder);
    const cache = join(folder, "target/.web/.c", name);
    const builds = readdirSync(cache).filter((file) => /^-?\d+$/.test(file));
    assert.equal(builds.length, 1);
    for (const key of imports) {
      assert.equal(digest(join(cache, builds[0], key + ".o")), hashes.get(key), key);
    }
    console.log(name + " linked the original WebAssembly objects");
  }
  console.log("native and browser builds linked the same archives");
}

try {
  if (process.argv[4] === "--graphics") graphics("window");
  else if (process.argv[4] === "--gpu") graphics("gpu");
  else if (process.argv[4] === "--views") graphics("views");
  else if (process.argv[4] === "--media") graphics("media");
  else portable();
} finally {
  rmSync(root, { recursive: true, force: true });
}
