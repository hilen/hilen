// Runs programs with `hl run --target web`, opens each link in a browser and
// compares what the terminal shows with a native run or an expected.txt.
import { type ChildProcess, spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

type Result = { code: number | null; output: string; errors: string };

const LIMIT = 60_000;
process.env.TZ = "Europe/Vilnius";
const [hl, name, ...programs] = process.argv.slice(2);
const playwright = createRequire(import.meta.resolve("../../libraries/formats/package.json"))("playwright-core");
const browser = await playwright[name].launch();

// A program with arguments is written like `examples/system/cli.hl -- demo -r src`.
function start(flags: string[], program: string, onError: (text: string) => void) {
  const child: ChildProcess = spawn(hl, ["run", ...flags, ...program.split(" ")], { stdio: ["ignore", "pipe", "pipe"] });
  const result: Result = { code: null, output: "", errors: "" };
  child.stdout!.setEncoding("utf8").on("data", (text) => (result.output += text));
  child.stderr!.setEncoding("utf8").on("data", (text) => onError((result.errors += text)));
  const timer = setTimeout(() => child.kill(), LIMIT);
  return new Promise<Result>((done) =>
    child.on("close", (code) => {
      clearTimeout(timer);
      done({ ...result, code });
    }),
  );
}

async function inBrowser(program: string) {
  const page = await browser.newPage({ timezoneId: process.env.TZ });
  const told: string[] = [];
  page.on("console", (message: { text(): string }) => told.push(message.text()));
  let opened = false;
  const result = await start(["--target", "web"], program, (errors) => {
    const link = /open (http:\S+)/.exec(errors)?.[1];
    if (!link || opened) return;
    opened = true;
    page.goto(link).catch((error: Error) => told.push(error.message));
  });
  const shown = await page.evaluate(() => document.body?.textContent ?? "").catch(() => "");
  await page.close();
  return { result, told: told.join("\n"), shown };
}

let failed = 0;
for (const program of programs) {
  const expected = join(program, "expected.txt");
  const wanted: Result = existsSync(expected)
    ? { code: 0, output: readFileSync(expected, "utf8"), errors: "" }
    : await start([], program, () => {});
  const { result, told, shown } = await inBrowser(program);
  // The lines of hl itself are not from the program.
  const own = (text: string) => text.split("\n").filter((line) => line && !/^(open http|built in|no change since)/.test(line));
  const reasons = own(wanted.errors);
  const good =
    result.code === wanted.code &&
    result.output === wanted.output &&
    own(result.errors).join("\n") === reasons.join("\n") &&
    (reasons.length ? reasons.every((line) => told.includes(line)) : told.trim() === wanted.output.trim());
  console.log(`${good ? "ok" : "failed"} ${program}`);
  if (good) continue;
  failed++;
  const short = (_: string, value: unknown) => (typeof value === "string" ? value.slice(0, 1500) : value);
  console.log(JSON.stringify({ wanted, result, told, shown }, short, 2));
}
console.log(`${browser.version()}: ${programs.length - failed} passed, ${failed} failed`);
await browser.close();
process.exit(failed ? 1 : 0);
