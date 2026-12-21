// Runs a browser build in Node, with the threads of the page script.
import { readFileSync, writeSync } from "node:fs";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import { type Message, type Start, inOrder, prepare, runThread } from "../../std/web/page.ts";

function startProgram(path: string) {
  const shared = prepare(new WebAssembly.Module(readFileSync(path)), [path], 4);
  const receive = inOrder((output) => {
    if ("exit" in output) process.exit(output.exit);
    writeSync(output.file, output.bytes);
  });
  const startWorker = (start: Start) => {
    const worker = new Worker(new URL(import.meta.url), { workerData: start });
    worker.on("message", (message: Message) => {
      if ("thread" in message) startWorker({ ...shared, thread: message.thread });
      else if ("operation" in message) throw new Error("window operations need a browser");
      else receive(message);
    });
  };
  startWorker(shared);
  setTimeout(() => {
    console.error("the program did not end");
    process.exit(1);
  }, 60_000);
}

if (isMainThread) startProgram(process.argv[2]);
else await runThread(workerData, (message) => parentPort!.postMessage(message));
