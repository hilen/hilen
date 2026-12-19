// Runs a Hilen program in a page. `make web-page` writes page.js from this file.

const THREADS = 0;
const ORDER = 1;

class Exit extends Error {
  code        ;
  constructor(code        ) {
    super(`exit ${code}`);
    this.code = code;
  }
}

const clock = () => performance.timeOrigin + performance.now();

export function prepare(module                    , words          , processors        )        {
  return {
    module,
    // The numbers are the ones hl gives the linker.
    memory: new WebAssembly.Memory({ initial: 512, maximum: 16384, shared: true }),
    counters: new Int32Array(new SharedArrayBuffer(8)),
    words,
    processors,
    began: clock(),
  };
}

// The outputs of 2 threads come over 2 channels and can overtake each other.
export function inOrder(handle                          ) {
  const early = new Map                ();
  let next = 0;
  return (output        ) => {
    early.set(output.order, output);
    for (let due = early.get(next); due; due = early.get(next)) {
      early.delete(next++);
      handle(due);
    }
  };
}

function systemCalls({ memory, counters, words, began }       , post                            ) {
  const view = () => new DataView(memory.buffer);
  const order = () => Atomics.add(counters, ORDER, 1);
  const argumentBytes = words.map((word) => new TextEncoder().encode(`${word}\0`));
  const now = (kind        ) => BigInt(Math.round((kind === 0 ? clock() : clock() - began) * 1e6));
  const calls                          = {
    proc_exit: (code        ) => {
      throw new Exit(code);
    },
    args_sizes_get: (count        , size        ) => {
      view().setUint32(count, argumentBytes.length, true);
      view().setUint32(
        size,
        argumentBytes.reduce((sum, word) => sum + word.length, 0),
        true,
      );
      return 0;
    },
    args_get: (list        , into        ) => {
      const bytes = new Uint8Array(memory.buffer);
      argumentBytes.forEach((word, i) => {
        view().setUint32(list + i * 4, into, true);
        bytes.set(word, into);
        into += word.length;
      });
      return 0;
    },
    environ_sizes_get: (count        , size        ) => {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
      return 0;
    },
    environ_get: () => 0,
    clock_time_get: (kind        , _        , into        ) => {
      view().setBigUint64(into, now(kind), true);
      return 0;
    },
    poll_oneoff: new WebAssembly.Suspending((from        , into        , count        , done        ) => {
      const data = view();
      if (count !== 1 || data.getUint8(from + 8) !== 0) return NOT_SUPPORTED;
      const until = data.getBigUint64(from + 24, true);
      const fixed = data.getUint16(from + 40, true) & 1;
      const wait = Number(fixed ? until - now(data.getUint32(from + 16, true)) : until) / 1e6;
      return new Promise((wake) =>
        pause(wait, () => {
          data.setBigUint64(into, data.getBigUint64(from, true), true);
          data.setUint32(into + 8, 0, true);
          data.setUint32(done, 1, true);
          wake(0);
        }),
      );
    }),
    // A character device with no right to seek is a terminal, so each line
    // comes out at its end. The input stays a plain file with nothing in it.
    fd_fdstat_get: (file        , into        ) => {
      new Uint8Array(memory.buffer).fill(0, into, into + 24);
      view().setUint8(into, file === 0 ? 4 : 2);
      return 0;
    },
    fd_read: (_file        , _parts        , _count        , got        ) => {
      view().setUint32(got, 0, true);
      return 0;
    },
    fd_write: (file        , parts        , count        , written        ) => {
      const data = view();
      const pieces               = [];
      for (let i = 0; i < count; i++) {
        const at = data.getUint32(parts + i * 8, true);
        pieces.push(new Uint8Array(memory.buffer).slice(at, at + data.getUint32(parts + i * 8 + 4, true)));
      }
      const bytes = new Uint8Array(pieces.reduce((sum, piece) => sum + piece.length, 0));
      let at = 0;
      for (const piece of pieces) {
        bytes.set(piece, at);
        at += piece.length;
      }
      if (at > 0) post({ order: order(), file, bytes });
      data.setUint32(written, at, true);
      return 0;
    },
    random_get: (into        , size        ) => {
      const bytes = new Uint8Array(size);
      for (let at = 0; at < size; at += 65536) crypto.getRandomValues(bytes.subarray(at, at + 65536));
      new Uint8Array(memory.buffer).set(bytes, into);
      return 0;
    },
    sched_yield: () => 0,
    fd_close: () => 0,
  };
  return new Proxy(calls, { get: (known, name        ) => known[name] ?? (() => NOT_SUPPORTED) });
}

const NOT_SUPPORTED = 58;
const LONGEST_TIMER = 2 ** 31 - 1;

function pause(milliseconds        , wake            ) {
  if (milliseconds > LONGEST_TIMER) setTimeout(() => pause(milliseconds - LONGEST_TIMER, wake), LONGEST_TIMER);
  else setTimeout(wake, milliseconds);
}

// A task has a stack of its own, and to switch stacks is to wait on a promise.
function taskStacks(exports                            ) {

  const stacks = new Map               ();
  const enter = (stack        ) =>
    new Promise      ((left, failed) => {
      const known = stacks.get(stack);
      if (known) {
        known.left = left;
        known.failed = failed;
        known.enter();
        return;
      }
      const fresh        = { left, failed, enter: () => {} };
      stacks.set(stack, fresh);
      WebAssembly.promising(exports().hilen_stack_start)(stack).then(
        () => {
          stacks.delete(stack);
          fresh.left();
        },
        (reason         ) => fresh.failed(reason),
      );
    });
  const leave = (stack        ) =>
    new Promise      ((resume) => {
      const known = stacks.get(stack) ;
      known.enter = resume;
      known.left();
    });
  return { stack_enter: new WebAssembly.Suspending(enter), stack_leave: new WebAssembly.Suspending(leave) };
}

function localTime(year        , month        , day        , hour        , minute        , second        ) {
  // The constructor reads a year below 100 as one of the 20th century.
  const date = new Date(2000, 0, 1);
  date.setFullYear(year + 1900, month, day);
  date.setHours(hour, minute, second, 0);
  return date.getTime();
}

export async function runThread(start       , post                            ) {
  const { module, memory, counters, processors, thread } = start;
  let exports                       = {};
  const exit = (code        ) => post({ order: Atomics.add(counters, ORDER, 1), exit: code });
  try {
    const instance = new WebAssembly.Instance(module, {
      env: { memory },
      hilen: {
        ...taskStacks(() => exports),
        processors: () => processors,
        zone: (stamp        ) => -60 * new Date(stamp).getTimezoneOffset(),
        local_time: localTime,
      },
      wasi: {
        "thread-spawn": (argument        ) => {
          const id = Atomics.add(counters, THREADS, 1) + 1;
          post({ thread: { id, argument } });
          return id;
        },
      },
      wasi_snapshot_preview1: systemCalls(start, post),
    });
    exports = instance.exports                        ;
    if (thread) {
      await WebAssembly.promising(exports.wasi_thread_start)(thread.id, thread.argument);
      return;
    }
    await WebAssembly.promising(exports._start)();
    exit(0);
  } catch (error) {
    if (error instanceof Exit) {
      exit(error.code);
      return;
    }
    const text = error instanceof Error ? (error.stack ?? error.message) : String(error);
    const bytes = new TextEncoder().encode(`error: ${text}\n`);
    post({ order: Atomics.add(counters, ORDER, 1), file: 2, bytes });
    exit(1);
  }
}

// hl writes it into the page. `report` is on under `hl run`, which shows the
// output in the terminal too.

function showLines() {
  const files = [1, 2].map(() => ({ decoder: new TextDecoder(), rest: "" }));
  return (file        , bytes            ) => {
    const state = files[file === 2 ? 1 : 0];
    const lines = (state.rest + state.decoder.decode(bytes, { stream: true })).split("\n");
    state.rest = lines.pop() ;
    for (const line of lines) (file === 2 ? console.error : console.log)(line);
  };
}

function reporter() {
  let sent = Promise.resolve();
  return (path        , body             ) => {
    sent = sent.then(
      () =>
        fetch(path, { method: "POST", body: body             }).then(
          () => {},
          () => {},
        ),
    );
  };
}

async function openPage() {
  const tell = (text        ) => {
    document.body.textContent = text;
    console.error(text);
  };
  if (!("Suspending" in WebAssembly)) {
    tell("This page needs Chrome 137, Firefox 153, Safari 27 or a newer version of one of them.");
    return;
  }
  if (!crossOriginIsolated) {
    tell(
      "The web server has to send this page over https with the headers " +
        "Cross-Origin-Opener-Policy: same-origin and Cross-Origin-Embedder-Policy: require-corp.",
    );
    return;
  }
  const program          = JSON.parse(document.getElementById("hilen") .textContent );
  const module = await WebAssembly.compileStreaming(fetch(encodeURIComponent(program.file)));
  const shared = prepare(module, program.words, navigator.hardwareConcurrency);
  const workers           = [];
  const show = showLines();
  const report = reporter();
  const receive = inOrder((output) => {
    if ("exit" in output) {
      for (const worker of workers) worker.terminate();
      if (program.report) report(`exit/${output.exit}`);
      return;
    }
    show(output.file, output.bytes);
    if (program.report) report(`output/${output.file}`, output.bytes);
  });
  // A worker that waits on a lock cannot start another one, so the page does.
  const startWorker = (start       ) => {
    const worker = new Worker(import.meta.url, { type: "module" });
    workers.push(worker);
    worker.onmessage = ({ data }                       ) => {
      if ("thread" in data) startWorker({ ...shared, thread: data.thread });
      else receive(data);
    };
    worker.postMessage(start);
  };
  startWorker(shared);
}

if (typeof document !== "undefined") {
  openPage().catch((error) => {
    document.body.textContent = `The program did not start: ${error.message}`;
    console.error(error);
  });
} else if (typeof WorkerGlobalScope !== "undefined") {
  onmessage = ({ data }                     ) => runThread(data, (message) => postMessage(message));
}
