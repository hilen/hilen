import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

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

try {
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
} finally {
  rmSync(root, { recursive: true, force: true });
}
