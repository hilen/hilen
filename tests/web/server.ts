// Checks the server of `hl run --target web` and a built page on another server.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createServer, request } from "node:http";
import { createRequire } from "node:module";

const [hl, name] = process.argv.slice(2);
const playwright = createRequire(import.meta.resolve("../../libraries/formats/package.json"))("playwright-core");
const browser = await playwright[name].launch();

const ask = (port: string, method: string, path: string, headers: Record<string, string>, body = "") =>
  new Promise<{ status: number; headers: Record<string, unknown> }>((done, failed) => {
    const call = request({ host: "127.0.0.1", port, method, path, headers: { "Content-Length": `${body.length}`, ...headers } }, (reply) => {
      reply.resume();
      done({ status: reply.statusCode!, headers: reply.headers });
    });
    call.on("error", failed).end(body);
  });

async function startRun() {
  const child = spawn(hl, ["run", "--target", "web", "tests/web/server/wait.hl"], { stdio: ["ignore", "pipe", "pipe"] });
  const ended = new Promise<number | string | null>((done) => child.on("close", (code, signal) => done(code ?? signal)));
  const port = await new Promise<string>((found) => {
    let errors = "";
    child.stderr.setEncoding("utf8").on("data", (text) => {
      errors += text;
      const link = /127\.0\.0\.1:(\d+)/.exec(errors);
      if (link) found(link[1]);
    });
  });
  return { child, ended, port };
}

async function interrupted() {
  const { child, ended } = await startRun();
  child.kill("SIGINT");
  assert.equal(await ended, "SIGINT");
  console.log("ok Ctrl C ends the run");
}

async function ownServer() {
  const { child, ended, port } = await startRun();
  let output = "";
  child.stdout.setEncoding("utf8").on("data", (text) => (output += text));
  const own = { Host: `127.0.0.1:${port}` };
  const trusted = { ...own, Origin: `http://127.0.0.1:${port}` };
  const page = await ask(port, "GET", "/", own);
  assert.equal(page.status, 200);
  assert.equal(page.headers["cross-origin-opener-policy"], "same-origin");
  assert.equal(page.headers["cross-origin-embedder-policy"], "require-corp");
  assert.equal((await ask(port, "GET", "/", { Host: "evil.example" })).status, 403);
  assert.equal((await ask(port, "GET", "/../hilen.toml", own)).status, 404);
  assert.equal((await ask(port, "POST", "/output/1", own, "no origin\n")).status, 403);
  assert.equal((await ask(port, "POST", "/exit/0", { ...own, Origin: "https://evil.example" })).status, 403);
  assert.equal((await ask(port, "POST", "/output/1", trusted, "from the page\n")).status, 200);
  assert.equal((await ask(port, "POST", "/exit/7", trusted)).status, 200);
  assert.equal(await ended, 7);
  assert.equal(output, "from the page\n");
  console.log("ok the server answers only its own page");
}

async function otherServer() {
  const built = spawnSync(hl, ["build", "--target", "web", "tests/web/page"], { stdio: "inherit" });
  assert.equal(built.status, 0);
  const kinds: Record<string, string> = { html: "text/html", js: "text/javascript", wasm: "application/wasm" };
  for (const missing of ["neither", "opener", "embedder", "both"]) {
    const isolated = missing === "neither";
    const server = createServer((call, reply) => {
      const file = call.url === "/" ? "index.html" : call.url!.slice(1);
      const headers: Record<string, string> = {};
      if (missing !== "opener" && missing !== "both") headers["Cross-Origin-Opener-Policy"] = "same-origin";
      if (missing !== "embedder" && missing !== "both") headers["Cross-Origin-Embedder-Policy"] = "require-corp";
      try {
        const content = readFileSync(`tests/web/page/target/web/${file}`);
        reply.writeHead(200, { "Content-Type": kinds[file.split(".").at(-1)!], ...headers }).end(content);
      } catch {
        reply.writeHead(404).end();
      }
    });
    await new Promise<void>((ready) => server.listen(0, "127.0.0.1", ready));
    const page = await browser.newPage();
    const told: string[] = [];
    page.on("console", (message: { text(): string }) => told.push(message.text()));
    const last = isolated ? "txt" : "require-corp.";
    await Promise.all([
      page.waitForEvent("console", (message) => message.text().endsWith(last)),
      page.goto(`http://127.0.0.1:${(server.address() as { port: number }).port}/`),
    ]);
    if (isolated) assert.equal(`${told.filter((line) => !line.includes("favicon")).join("\n")}\n`, readFileSync("tests/web/page/expected.txt", "utf8"));
    else assert.match(await page.evaluate(() => document.body.textContent), /^The web server has to send this page over https with the headers/);
    console.log("ok missing headers", missing);
    await page.close();
    server.close();
  }
  console.log("ok a built page runs on another server and names the headers it misses");
}

async function oldBrowser() {
  const page = await browser.newPage();
  await page.addInitScript(() => {
    delete (WebAssembly as unknown as Record<string, unknown>).Suspending;
  });
  const server = createServer((call, reply) => {
    const file = call.url === "/" ? "index.html" : "page.js";
    reply.writeHead(200, { "Content-Type": file === "page.js" ? "text/javascript" : "text/html" });
    reply.end(readFileSync(`tests/web/page/target/web/${file}`));
  });
  await new Promise<void>((ready) => server.listen(0, "127.0.0.1", ready));
  await page.goto(`http://127.0.0.1:${(server.address() as { port: number }).port}/`);
  await page.waitForFunction(() => document.body.textContent !== "");
  assert.match(await page.evaluate(() => document.body.textContent), /^This page needs Chrome 137, Firefox 153, Safari 27/);
  await page.close();
  server.close();
  console.log("ok an old browser gets a message");
}

await interrupted();
await ownServer();
await otherServer();
await oldBrowser();
await browser.close();
process.exit(0);
