import { createRequire } from "node:module";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { readFileSync } from "node:fs";
import { join } from "node:path";

export const engines = createRequire(import.meta.resolve("../../libraries/formats/package.json"))("playwright-core");
export const isolation = { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" };

export async function serveProgram(page, folder: string, name: string, extra?: string) {
  const files = new Map([
    ["/", { type: "text/html", body: readFileSync(join(folder, "index.html"), "utf8").replace('"report":false', '"report":true') }],
    ["/page.js", { type: "text/javascript", body: readFileSync(join(folder, "page.js")) }],
    ["/" + name + ".wasm", { type: "application/wasm", body: readFileSync(join(folder, name + ".wasm")) }],
  ]);
  if (extra) files.set("/second.wasm", { type: "application/wasm", body: readFileSync(extra) });
  const server = createServer((request, reply) => {
    const file = files.get(request.url!.split("?")[0]);
    request.resume();
    if (file) reply.writeHead(200, { ...isolation, "Content-Type": file.type }).end(file.body);
    else reply.writeHead(204).end();
  });
  await new Promise<void>((ready) => server.listen(0, "127.0.0.1", ready));
  page.once("close", () => server.close());
  return "http://127.0.0.1:" + (server.address() as AddressInfo).port + "/";
}

export async function capabilities(browser, engine: string) {
  const page = await browser.newPage();
  const server = createServer((_, reply) => reply.writeHead(200, { ...isolation, "Content-Type": "text/html" }).end("<body></body>"));
  try {
    await new Promise<void>((ready) => server.listen(0, "127.0.0.1", ready));
    await page.goto("http://127.0.0.1:" + (server.address() as AddressInfo).port);
    const features = await page.evaluate(async () => {
      const adapter = await navigator.gpu?.requestAdapter().catch(() => null);
      const info = adapter?.info;
      return {
        isolated: crossOriginIsolated, shared: typeof SharedArrayBuffer !== "undefined",
        suspending: "Suspending" in WebAssembly, promising: "promising" in WebAssembly,
        canvas: typeof OffscreenCanvas !== "undefined", wakeLock: !!navigator.wakeLock,
        media: !!navigator.mediaDevices, gpu: !!navigator.gpu,
        adapter: !adapter ? null : { vendor: info?.vendor, architecture: info?.architecture, description: info?.description,
          fallback: info?.isFallbackAdapter ?? null },
      };
    });
    console.log(JSON.stringify({ engine, version: browser.version(), ...features }));
    return features;
  } finally {
    await page.close();
    server.close();
  }
}

if (import.meta.main) {
  for (const name of process.argv.slice(2)) {
    const browser = await engines[name].launch({ timeout: 15000 });
    try { await capabilities(browser, name); }
    finally { await browser.close(); }
  }
}
