// Runs a Hilen program in a page. `make web-page` writes page.js from this file.
import { pageUI } from "./ui.ts";
import { browserAccess } from "./access.ts";
import { browserMedia } from "./media.ts";

type Thread = { id: number; argument: number };
type Output = { order: number } & ({ file: number; bytes: Uint8Array } | { exit: number });
type PageRequest = { service: "window" | "gpu" | "ui" | "file"; operation: string; args: number[]; reply: SharedArrayBuffer };
export type Message = Output | { thread: Thread } | PageRequest;
export type Start = {
  module: WebAssembly.Module;
  memory: WebAssembly.Memory;
  counters: Int32Array;
  words: string[];
  processors: number;
  began: number;
  thread?: Thread;
};
type Call = (...values: number[]) => number;

const THREADS = 0;
const ORDER = 1;

class Exit extends Error {
  code: number;
  constructor(code: number) {
    super(`exit ${code}`);
    this.code = code;
  }
}

const clock = () => performance.timeOrigin + performance.now();

export function prepare(module: WebAssembly.Module, words: string[], processors: number): Start {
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
export function inOrder(handle: (output: Output) => void) {
  const early = new Map<number, Output>();
  let next = 0;
  return (output: Output) => {
    early.set(output.order, output);
    for (let due = early.get(next); due; due = early.get(next)) {
      early.delete(next++);
      handle(due);
    }
  };
}

function systemCalls({ memory, counters, words, began }: Start, post: (message: Message) => void) {
  const view = () => new DataView(memory.buffer);
  const order = () => Atomics.add(counters, ORDER, 1);
  const argumentBytes = words.map((word) => new TextEncoder().encode(`${word}\0`));
  const now = (kind: number) => BigInt(Math.round((kind === 0 ? clock() : clock() - began) * 1e6));
  const calls: Record<string, unknown> = {
    proc_exit: (code: number) => {
      throw new Exit(code);
    },
    args_sizes_get: (count: number, size: number) => {
      view().setUint32(count, argumentBytes.length, true);
      view().setUint32(
        size,
        argumentBytes.reduce((sum, word) => sum + word.length, 0),
        true,
      );
      return 0;
    },
    args_get: (list: number, into: number) => {
      const bytes = new Uint8Array(memory.buffer);
      argumentBytes.forEach((word, i) => {
        view().setUint32(list + i * 4, into, true);
        bytes.set(word, into);
        into += word.length;
      });
      return 0;
    },
    environ_sizes_get: (count: number, size: number) => {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
      return 0;
    },
    environ_get: () => 0,
    clock_time_get: (kind: number, _: bigint, into: number) => {
      view().setBigUint64(into, now(kind), true);
      return 0;
    },
    poll_oneoff: new WebAssembly.Suspending((from: number, into: number, count: number, done: number) => {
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
    fd_fdstat_get: (file: number, into: number) => {
      new Uint8Array(memory.buffer).fill(0, into, into + 24);
      view().setUint8(into, file === 0 ? 4 : 2);
      return 0;
    },
    fd_read: (_file: number, _parts: number, _count: number, got: number) => {
      view().setUint32(got, 0, true);
      return 0;
    },
    fd_write: (file: number, parts: number, count: number, written: number) => {
      const data = view();
      const pieces: Uint8Array[] = [];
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
    random_get: (into: number, size: number) => {
      const bytes = new Uint8Array(size);
      for (let at = 0; at < size; at += 65536) crypto.getRandomValues(bytes.subarray(at, at + 65536));
      new Uint8Array(memory.buffer).set(bytes, into);
      return 0;
    },
    sched_yield: () => 0,
    fd_close: () => 0,
  };
  return new Proxy(calls, { get: (known, name: string) => known[name] ?? (() => NOT_SUPPORTED) });
}

const NOT_SUPPORTED = 58;
const LONGEST_TIMER = 2 ** 31 - 1;

function pause(milliseconds: number, wake: () => void) {
  if (milliseconds > LONGEST_TIMER) setTimeout(() => pause(milliseconds - LONGEST_TIMER, wake), LONGEST_TIMER);
  else setTimeout(wake, milliseconds);
}

// A task has a stack of its own, and to switch stacks is to wait on a promise.
function taskStacks(exports: () => Record<string, Call>) {
  type Stack = { left: () => void; failed: (reason: unknown) => void; enter: () => void };
  const stacks = new Map<number, Stack>();
  const enter = (stack: number) =>
    new Promise<void>((left, failed) => {
      const known = stacks.get(stack);
      if (known) {
        known.left = left;
        known.failed = failed;
        known.enter();
        return;
      }
      const fresh: Stack = { left, failed, enter: () => {} };
      stacks.set(stack, fresh);
      WebAssembly.promising(exports().hilen_stack_start)(stack).then(
        () => {
          stacks.delete(stack);
          fresh.left();
        },
        (reason: unknown) => fresh.failed(reason),
      );
    });
  const leave = (stack: number) =>
    new Promise<void>((resume) => {
      const known = stacks.get(stack)!;
      known.enter = resume;
      known.left();
    });
  return { stack_enter: new WebAssembly.Suspending(enter), stack_leave: new WebAssembly.Suspending(leave) };
}

function localTime(year: number, month: number, day: number, hour: number, minute: number, second: number) {
  // The constructor reads a year below 100 as one of the 20th century.
  const date = new Date(2000, 0, 1);
  date.setFullYear(year + 1900, month, day);
  date.setHours(hour, minute, second, 0);
  return date.getTime();
}

function pageImports(post: (message: Message) => void, service: PageRequest["service"], imports: WebAssembly.ModuleImportDescriptor[]) {
  const reply = new SharedArrayBuffer(16);
  const status = new Int32Array(reply, 0, 1);
  const result = new Float64Array(reply, 8);
  const call = (operation: string) => {
    if (operation.startsWith("screen_") && typeof Atomics.waitAsync === "function") {
      return new WebAssembly.Suspending(async (...args: number[]) => {
        const reply = new SharedArrayBuffer(16);
        const status = new Int32Array(reply, 0, 1);
        post({ service, operation, args, reply });
        await Atomics.waitAsync(status, 0, 0).value;
        if (Atomics.load(status, 0) !== 1) throw new Error(`${service} ${operation} failed`);
        return new Float64Array(reply, 8)[0];
      });
    }
    return (...args: number[]) => {
      Atomics.store(status, 0, 0);
      post({ service, operation, args: args.map(Number), reply });
      Atomics.wait(status, 0, 0);
      if (Atomics.load(status, 0) !== 1) throw new Error(`${service} ${operation} failed`);
      return result[0];
    };
  };
  const names = imports.filter((entry) => entry.module === "hilen_" + service).map((entry) => entry.name);
  return Object.fromEntries(names.map((name) => [name, call(name)]));
}

type Input = { kind: number; key?: string; released?: boolean; point?: number[]; text?: string; start?: number; length?: number; contact?: number; touch?: number[] };
type ViewEvent = { kind: number; key?: string; physical?: string; held?: boolean[]; x?: number; y?: number; dx?: number; dy?: number; file?: File; path?: string };

function watchCanvas(canvas: HTMLCanvasElement, keyboard: (event: KeyboardEvent) => void, clipboard: boolean, textEvent: (event: Input) => void) {
  const listeners = new AbortController();
  const options = { signal: listeners.signal };
  const queues = new Set<ViewEvent[]>();
  const send = (event: ViewEvent) => {
    for (const queue of queues) queue.push(event);
  };
  const editor = document.createElement("textarea");
  editor.setAttribute("aria-label", canvas.getAttribute("aria-label") || "Text input");
  editor.style.cssText = "position:fixed;left:0;top:0;width:1px;height:1px;opacity:0;pointer-events:none";
  editor.autocomplete = "off";
  editor.spellcheck = false;
  editor.tabIndex = -1;
  document.body.append(editor);
  let composing = false;
  let pending: ViewEvent | undefined;
  const commit = (value: string) => {
    if (value) textEvent({ kind: 7, text: value });
    for (const symbol of value) {
      if (symbol === "\0") continue;
      send({ kind: 8, key: symbol === "\n" ? "Enter" : symbol, physical: pending?.physical, held: pending?.held });
    }
    pending = undefined;
    editor.value = "";
  };
  const cancel = () => {
    composing = false;
    pending = undefined;
    editor.value = "";
  };
  editor.addEventListener("compositionstart", () => {
    pending = undefined;
    composing = true;
  }, options);
  editor.addEventListener("compositionupdate", (event) => {
    if (composing) textEvent({ kind: 8, text: event.data, start: 0, length: [...event.data].length });
  }, options);
  editor.addEventListener("compositionend", (event) => {
    if (!composing) return;
    composing = false;
    commit(event.data);
  }, options);
  editor.addEventListener("beforeinput", (event) => {
    if (composing || event.isComposing) return;
    const key = event.inputType === "deleteContentBackward" ? "Backspace"
      : event.inputType === "deleteContentForward" ? "Delete" : event.inputType === "insertLineBreak" ? "Enter" : "";
    if (key) {
      event.preventDefault();
      send({ kind: 8, key });
    }
  }, options);
  editor.addEventListener("input", (event) => {
    const input = event as InputEvent;
    if (composing || input.isComposing) return;
    if (input.inputType === "insertFromComposition") editor.value = "";
    else commit(editor.value);
  }, options);
  const key = (event: KeyboardEvent) => {
    if (composing || event.isComposing || event.key === "Process" || event.key === "Dead") return;
    keyboard(event);
    const down = event.type === "keydown";
    const altGraph = event.getModifierState("AltGraph");
    const held = [event.ctrlKey && !altGraph, event.metaKey, event.altKey && !altGraph, event.shiftKey];
    if (clipboard && down && (held[0] || held[1]) && /^[cvx]$/i.test(event.key)) return;
    let physical = event.code.replace(/^Key([A-Z])$/, "$1").replace(/^Digit([0-9])$/, "$1");
    if (/^[A-Z]$/.test(physical) && !event.shiftKey) physical = physical.toLowerCase();
    const item = { kind: down ? 8 : 9, key: event.key, physical, held };
    if (down && !held[0] && !held[1] && [...event.key].length === 1) {
      pending = item;
      return;
    }
    pending = undefined;
    if (down && ["Enter", "Tab", "Backspace", "Delete"].includes(event.key)) event.preventDefault();
    send(item);
  };
  editor.addEventListener("keydown", key, options);
  editor.addEventListener("keyup", key, options);
  if (clipboard) {
    editor.addEventListener("paste", (event) => {
      if (!event.clipboardData || composing) return;
      event.preventDefault();
      const picture = Array.from(event.clipboardData.files).find((file) => file.type === "image/png");
      if (picture) send({ kind: 19, file: picture });
      else if (event.clipboardData.types.includes("text/plain")) {
        const value = event.clipboardData.getData("text/plain");
        send({ kind: 18, file: new File([value], "paste.txt") });
      }
    }, options);
    for (const action of ["copy", "cut"] as const) {
      editor.addEventListener(action, (event) => {
        if (composing) return;
        event.preventDefault();
        send({ kind: action === "copy" ? 20 : 21 });
      }, options);
    }
  }
  canvas.addEventListener("dragover", (event) => {
    if (event.dataTransfer?.types.includes("Files")) event.preventDefault();
  }, options);
  canvas.addEventListener("drop", (event) => {
    event.preventDefault();
    for (const file of Array.from(event.dataTransfer?.files ?? [])) send({ kind: 14, file });
  }, options);
  const blur = () => { cancel(); send({ kind: 10 }); };
  editor.addEventListener("blur", blur, options);
  editor.addEventListener("focus", () => send({ kind: 15 }), options);
  window.addEventListener("blur", cancel, options);
  document.addEventListener("visibilitychange", () => send({ kind: document.hidden ? 16 : 17 }), options);
  const pointer = (event: PointerEvent) => {
    if (!event.isPrimary) return;
    const bounds = canvas.getBoundingClientRect();
    const kind = event.type === "pointermove" ? 3 : event.type === "pointerup" ? 2 : [1, 5, 4, 6, 7][event.button];
    if (!kind || (kind === 2 && event.button !== 0)) return;
    if (event.type === "pointerdown") {
      event.preventDefault();
      editor.focus({ preventScroll: true });
    }
    send({ kind, x: event.clientX - bounds.left, y: event.clientY - bounds.top, dx: event.movementX, dy: event.movementY });
  };
  canvas.addEventListener("pointerdown", pointer, options);
  canvas.addEventListener("pointerup", pointer, options);
  canvas.addEventListener("pointermove", pointer, options);
  canvas.addEventListener("pointerleave", () => send({ kind: 11 }), options);
  canvas.addEventListener("pointercancel", blur, options);
  canvas.addEventListener("wheel", (event) => {
    send({ kind: 12, x: event.offsetX, y: event.offsetY, dx: -event.deltaX, dy: -event.deltaY });
  }, options);
  if (!canvas.hidden) editor.focus({ preventScroll: true });
  return { queues, cancel, position(x: number, y: number, width: number, height: number, cursor: number) {
    const bounds = canvas.getBoundingClientRect();
    editor.style.left = `${bounds.left + x + Math.max(0, Math.min(cursor, width))}px`;
    editor.style.top = `${bounds.top + y + height}px`;
  }, close() {
    listeners.abort();
    editor.remove();
    queues.clear();
    canvas.style.cursor = "";
  } };
}

function attachCanvas(title: string, visible: boolean, clipboard: boolean) {
  const canvas = document.createElement("canvas");
  canvas.tabIndex = 0;
  canvas.setAttribute("aria-label", title);
  canvas.style.cssText = "position:fixed;inset:0;width:100%;height:100%;touch-action:none";
  canvas.hidden = !visible;
  document.body.append(canvas);
  const events: Input[] = [];
  let input: ReturnType<typeof watchCanvas> | undefined;
  let textInput = false;
  let textArea: Parameters<ReturnType<typeof watchCanvas>["position"]> | undefined;
  const listeners = new AbortController();
  const options = { signal: listeners.signal };
  const sizes = [0, 0, 0, 0];
  const redraw = () => {
    if (!document.hidden && events.at(-1)?.kind !== 1) events.push({ kind: 1 });
  };
  const measure = () => {
    const { width, height } = canvas.getBoundingClientRect();
    const next = [width, height, width * devicePixelRatio, height * devicePixelRatio].map(Math.round);
    if (next.every((value, i) => value === sizes[i])) return;
    if (canvas.width !== next[2]) canvas.width = next[2];
    if (canvas.height !== next[3]) canvas.height = next[3];
    sizes.splice(0, 4, ...next);
    if (events.at(-1)?.kind !== 2) events.push({ kind: 2 });
  };
  const scale = () => {
    measure();
    matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener("change", scale, { ...options, once: true });
  };
  scale();
  events.length = 0;
  redraw();
  const observer = new ResizeObserver(measure);
  observer.observe(canvas);
  window.addEventListener("resize", measure, options);
  const contacts = new Map<number, number[]>();
  const cancelTouches = () => {
    for (const [contact, touch] of contacts) events.push({ kind: 12, contact, touch });
    contacts.clear();
  };
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) cancelTouches();
    events.push({ kind: document.hidden ? 13 : 14 });
    redraw();
  }, options);
  window.addEventListener("pageshow", redraw, options);

  let pressed: { id: number; x: number; y: number } | undefined;
  const controls = new Set<string>();
  const cancel = () => {
    if (pressed && canvas.hasPointerCapture(pressed.id)) canvas.releasePointerCapture(pressed.id);
    pressed = undefined;
  };
  const blur = () => {
    controls.clear();
    cancel();
    cancelTouches();
  };
  window.addEventListener("blur", blur, options);
  canvas.addEventListener("blur", blur, options);
  canvas.addEventListener("pointerdown", (event) => {
    if (!event.isPrimary || event.button !== 0 || pressed) return;
    if (!input) canvas.focus();
    canvas.setPointerCapture(event.pointerId);
    const bounds = canvas.getBoundingClientRect();
    pressed = { id: event.pointerId, x: event.clientX - bounds.left, y: event.clientY - bounds.top };
  }, options);
  canvas.addEventListener("pointerup", (event) => {
    if (!pressed || pressed.id !== event.pointerId) return;
    const { x, y } = pressed;
    cancel();
    const bounds = canvas.getBoundingClientRect();
    if (Math.hypot(event.clientX - bounds.left - x, event.clientY - bounds.top - y) <= 8) {
      events.push({ kind: 4, point: [x, y] });
    }
  }, options);
  const interrupted = (event: PointerEvent) => {
    if (pressed?.id === event.pointerId) cancel();
  };
  canvas.addEventListener("pointercancel", interrupted, options);
  canvas.addEventListener("lostpointercapture", interrupted, options);
  const touch = (event: PointerEvent) => {
    if (event.pointerType !== "touch" || document.hidden) return;
    const contact = event.pointerId;
    const kind = event.type === "pointerdown" ? 9 : event.type === "pointermove" ? 10 : event.type === "pointerup" ? 11 : 12;
    if (contacts.has(contact) === (kind === 9)) return;
    const bounds = canvas.getBoundingClientRect();
    const point = [event.clientX - bounds.left, event.clientY - bounds.top, event.pressure];
    if (kind < 11) contacts.set(contact, point);
    else contacts.delete(contact);
    events.push({ kind, contact, touch: point });
  };
  for (const event of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"] as const) {
    canvas.addEventListener(event, touch, options);
  }
  const keyboard = (event: KeyboardEvent) => {
    if (event.repeat || event.isComposing) return;
    const down = event.type === "keydown";
    const code = event.code;
    let released = false;
    if (code === "ControlLeft" || code === "ControlRight") {
      if (down) controls.add(code);
      else released = controls.delete(code) && controls.size === 0;
    }
    const key = code.replace(/^(Key|Digit|Arrow)/, "").replace(/^(Control|Shift|Alt|Meta)(Left|Right)$/, "$2 $1")
      .replace("Control", "Ctrl").replace(/^Enter$/, "Return");
    events.push({ kind: down ? 5 : 6, key, released });
  };
  canvas.addEventListener("keydown", keyboard, options);
  canvas.addEventListener("keyup", keyboard, options);
  if (visible) canvas.focus();
  const editor = () => {
    if (!input) {
      input = watchCanvas(canvas, keyboard, clipboard, (event) => {
        if (textInput) events.push(event);
      });
      if (textArea) input.position(...textArea);
    }
    return input;
  };
  const closeEditor = () => {
    if (textInput || !input || input.queues.size) return;
    input.close();
    input = undefined;
    if (!canvas.hidden) canvas.focus();
  };
  const edges = ["left", "top", "right", "bottom"];
  for (const edge of edges) canvas.style.setProperty(`--safe-${edge}`, `env(safe-area-inset-${edge}, 0px)`);
  return {
    canvas, events, sizes, measure, refs: 1, key: "", released: false, point: [0, 0], current: undefined as Input | undefined,
    textInput(enabled: boolean) {
      textInput = enabled;
      if (enabled) editor();
      else closeEditor();
      return 1;
    },
    textArea(x: number, y: number, width: number, height: number, cursor: number) {
      if (width < 0 || height < 0) return 0;
      textArea = [x, y, width, height, cursor];
      input?.position(...textArea);
      return 1;
    },
    safeInset(edge: number) {
      return Math.round(parseFloat(getComputedStyle(canvas).getPropertyValue(`--safe-${edges[edge]}`))) || 0;
    },
    watch(queue: ViewEvent[]) {
      editor().queues.add(queue);
    },
    unwatch(queue: ViewEvent[]) {
      input?.queues.delete(queue);
      closeEditor();
    },
    deactivate() { input?.cancel(); },
    close() {
      input?.close();
      listeners.abort();
      observer.disconnect();
      blur();
      canvas.remove();
    },
  };
}

function readString(memory: WebAssembly.Memory, address: number) {
  const bytes = new Uint8Array(memory.buffer);
  if (address <= 0 || address >= bytes.length) throw new RangeError("invalid string");
  const end = bytes.indexOf(0, address);
  if (end < 0) throw new RangeError("unterminated string");
  return new TextDecoder().decode(bytes.slice(address, end));
}

function pageWindows(memory: WebAssembly.Memory, clipboard: boolean, access: ReturnType<typeof browserAccess>, releaseMedia: () => void) {
  const streams = new Map<number, { queue: ViewEvent[]; current: ViewEvent }>();
  let stream = 0;
  let active: ReturnType<typeof attachCanvas> | undefined;
  let handle = 0;
  const close = () => {
    releaseMedia();
    access.close();
    streams.clear();
    active?.close();
    active = undefined;
  };
  const run = ({ operation, args, service }: PageRequest) => {
    const [id, a, b, visible] = args;
    if (service === "file") return access.read(operation, args);
    if (operation === "screen_active") {
      if (!id) active?.deactivate();
      return 0;
    }
    if (operation === "events_new") {
      if (!active || id !== handle) return 0;
      const queue: ViewEvent[] = [];
      active.watch(queue);
      streams.set(++stream, { queue, current: { kind: 0 } });
      return stream;
    }
    if (operation.startsWith("events_")) {
      const state = streams.get(id);
      if (!state || !active) return operation === "events_next" ? -1 : 0;
      const { current, queue } = state;
      const releasePaste = () => {
        if (current.path && (current.kind === 18 || current.kind === 19)) access.release(current.path);
      };
      switch (operation) {
        case "events_drop":
          releasePaste();
          active.unwatch(queue);
          streams.delete(id);
          return 0;
        case "events_next":
          releasePaste();
          state.current = { ...(queue.shift() ?? { kind: 0 }) };
          if (state.current.file) state.current.path = access.add(state.current.file);
          return state.current.kind;
        case "events_file":
          access.string(a, b, current.path ?? "");
          return 0;
        case "events_pick": return access.pick(a, b, visible, args[4]);
        case "events_copy": return access.copy(a, b, visible, args[4], args[5]);
        case "events_coord": return (a ? current.y : current.x) ?? 0;
        case "events_motion": return (a ? current.dy : current.dx) ?? 0;
        case "events_modifier": return Number(!!current.held?.[a]);
        case "events_key": {
          const value = (a ? current.physical : current.key) ?? "";
          const encoded = new TextEncoder().encode(value + "\0");
          if (b <= 0 || encoded.length > visible || b + visible > memory.buffer.byteLength) throw new RangeError("invalid event key buffer");
          new Uint8Array(memory.buffer, b, visible).set(encoded);
          return 0;
        }
        case "events_cursor":
          active.canvas.style.cursor = ["default", "pointer", "ew-resize", "text", "ns-resize"][a] ?? "default";
          return 1;
        case "events_mouse":
          if (a) return 0;
          active.canvas.style.cursor = b ? "none" : "default";
          return 1;
        default: throw new Error("unknown input operation");
      }
    }
    if (operation === "open") {
      if (active || a <= 0 || b <= 0 || handle === 0x7fffffff) return 0;
      active = attachCanvas(readString(memory, id), !!visible, clipboard);
      return ++handle;
    }
    if (!active || id !== handle) {
      if (operation === "drop") return 0;
      throw new Error("invalid window handle");
    }
    switch (operation) {
      case "retain": active.refs++; break;
      case "drop": if (--active.refs === 0) close(); break;
      case "dimension": active.measure(); return active.sizes[a] ?? -1;
      case "pointer": return active.point[a] ?? 0;
      case "text_input": return active.textInput(!!a);
      case "text_input_area": return active.textArea(a, b, visible, args[4], args[5]);
      case "text": {
        const bytes = new TextEncoder().encode((active.current?.text ?? "") + "\0");
        if (a && bytes.length <= b) new Uint8Array(memory.buffer, a, bytes.length).set(bytes);
        return bytes.length;
      }
      case "edit_start": return active.current?.start ?? -1;
      case "edit_length": return active.current?.length ?? -1;
      case "scale": return devicePixelRatio;
      case "safe_inset": return active.safeInset(a);
      case "suspended": return Number(document.hidden);
      case "touch_id": return active.current?.contact ?? 0;
      case "touch": return active.current?.touch?.[a] ?? 0;
      case "control_released": return Number(active.released);
      case "poll": {
        const event = active.events.shift();
        active.current = event;
        active.released = !!event?.released;
        if (event?.point) active.point = event.point;
        if (event?.key !== undefined) active.key = event.key;
        return event?.kind ?? 0;
      }
      case "key": {
        const bytes = new TextEncoder().encode(active.key + "\0");
        if (a <= 0 || bytes.length > b || a + b > memory.buffer.byteLength) throw new RangeError("invalid key buffer");
        new Uint8Array(memory.buffer, a, b).set(bytes);
        break;
      }
      default: throw new Error("unknown window operation");
    }
    return 0;
  };
  return { close, run, retain(id: number) {
    if (!active || id !== handle) throw new Error("invalid window handle");
    const target = active;
    target.refs++;
    return { canvas: target.canvas, measure: target.measure, drop() {
      if (--target.refs === 0 && active === target) close();
    } };
  } };
}

type DeviceState = { device: GPUDevice; refs: number; failure: string };
type CanvasTarget = ReturnType<ReturnType<typeof pageWindows>["retain"]>;
type Surface = { owner: DeviceState } & (
  { texture: GPUTexture } | { target: CanvasTarget; context: GPUCanvasContext }
);

function pageGPU(memory: WebAssembly.Memory, windows: ReturnType<typeof pageWindows>) {
  const devices = new Map<number, DeviceState>();
  const surfaces = new Map<number, Surface>();
  const pipelines = new Map<number, { owner: DeviceState; pipeline: GPURenderPipeline }>();
  let next = 1;
  let closed = false;
  const format = "bgra8unorm";
  const usage = () => GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC | GPUTextureUsage.COPY_DST;
  const check = (owner: DeviceState) => {
    if (closed) throw new Error("page closed");
    if (owner.failure) throw new Error(owner.failure);
  };
  const release = (owner: DeviceState) => {
    if (--owner.refs === 0) owner.device.destroy();
  };
  const dropSurface = (surface: Surface) => {
    if ("texture" in surface) surface.texture.destroy();
    else {
      surface.context.unconfigure();
      surface.target.drop();
    }
    release(surface.owner);
  };
  const close = () => {
    closed = true;
    for (const surface of surfaces.values()) dropSurface(surface);
    for (const { owner } of pipelines.values()) release(owner);
    for (const owner of devices.values()) release(owner);
    surfaces.clear();
    pipelines.clear();
    devices.clear();
  };
  async function checked<T>(owner: DeviceState, work: () => T, discard?: (result: T | undefined) => void): Promise<T> {
    check(owner);
    const { device } = owner;
    device.pushErrorScope("out-of-memory");
    device.pushErrorScope("validation");
    let result: T | undefined;
    try {
      try {
        result = work();
      } finally {
        const [validation, allocation] = await Promise.all([device.popErrorScope(), device.popErrorScope()]);
        check(owner);
        const error = validation ?? allocation;
        if (error) throw new Error(error.message);
      }
      return result;
    } catch (error) {
      discard?.(result);
      throw error;
    }
  }
  async function frame(surface: Surface, operation: string, a: number, b: number, width: number, height: number) {
    const { owner } = surface;
    const { device } = owner;
    const program = pipelines.get(a);
    if (operation === "draw") {
      if (!program || program.owner !== owner) throw new Error("pipeline belongs to another device");
      if (b <= 0) throw new Error("vertex count must be positive");
    } else if (a <= 0 || width <= 0 || height <= 0 || b !== width * height * 4 || a + b > memory.buffer.byteLength) {
      throw new Error("expected four bytes per pixel");
    }
    if ("target" in surface) {
      surface.target.measure();
      const canvas = surface.target.canvas;
      if (document.hidden || !canvas.width || !canvas.height) return 2;
      if (operation === "present_bgra" && (width !== canvas.width || height !== canvas.height)) return 2;
    } else if (operation === "present_bgra" && (width !== surface.texture.width || height !== surface.texture.height)) {
      throw new Error("image size differs from texture");
    }
    await checked(owner, () => {
      const texture = "texture" in surface ? surface.texture : surface.context.getCurrentTexture();
      if (operation === "present_bgra") {
        const pixels = new Uint8Array(memory.buffer, a, b).slice();
        device.queue.writeTexture({ texture }, pixels, { bytesPerRow: width * 4 }, [width, height]);
      } else {
        const encoder = device.createCommandEncoder();
        const pass = encoder.beginRenderPass({ colorAttachments: [{
          view: texture.createView(), loadOp: "clear", storeOp: "store",
          clearValue: { r: 3 / 255, g: 5 / 255, b: 13 / 255, a: 1 },
        }] });
        pass.setPipeline(program!.pipeline);
        pass.draw(b);
        pass.end();
        device.queue.submit([encoder.finish()]);
      }
    });
    await device.queue.onSubmittedWorkDone();
    check(owner);
    return 1;
  }
  async function perform({ operation, args: [, id, a, b, width, height] }: PageRequest) {
    if (closed) throw new Error("page closed");
    if (operation === "request") {
      if (!navigator.gpu) throw new Error("WebGPU is unavailable");
      const adapter = await navigator.gpu.requestAdapter();
      if (!adapter) throw new Error("no WebGPU adapter");
      if (closed) throw new Error("page closed");
      const device = await adapter.requestDevice();
      if (closed) {
        device.destroy();
        throw new Error("page closed");
      }
      const owner = { device, refs: 1, failure: "" };
      device.lost.then((info) => { owner.failure = "device lost: " + info.message; });
      devices.set(next, owner);
      return next++;
    }
    if (operation === "surface_drop") {
      const surface = surfaces.get(id);
      if (surface && surfaces.delete(id)) dropSurface(surface);
      return 0;
    }
    if (operation === "pipeline_drop") {
      const program = pipelines.get(id);
      if (program && pipelines.delete(id)) release(program.owner);
      return 0;
    }
    if (operation === "draw" || operation === "present_bgra") {
      const surface = surfaces.get(id);
      if (!surface) throw new Error("invalid surface");
      check(surface.owner);
      return frame(surface, operation, a, b, width, height);
    }
    const owner = devices.get(id);
    if (operation === "drop") {
      if (owner && devices.delete(id)) release(owner);
      return 0;
    }
    if (!owner) throw new Error("invalid device");
    check(owner);
    const { device } = owner;
    if (operation === "ready") return 1;
    if (operation === "pipeline") {
      const code = readString(memory, a);
      const module = await checked(owner, () => device.createShaderModule({ code }));
      const pipeline = await device.createRenderPipelineAsync({
        layout: "auto", vertex: { module }, fragment: { module, targets: [{ format }] },
      });
      check(owner);
      pipelines.set(next, { owner, pipeline });
    } else if (operation === "offscreen") {
      if (a <= 0 || b <= 0) throw new Error("texture dimensions must be positive");
      const texture = await checked(owner, () => device.createTexture({ size: [a, b], format, usage: usage() }), (value) => value?.destroy());
      surfaces.set(next, { owner, texture });
    } else if (operation === "surface") {
      const target = windows.retain(a);
      try {
        for (const surface of surfaces.values()) {
          if ("target" in surface && surface.target.canvas === target.canvas) throw new Error("canvas already in use");
        }
        const context = target.canvas.getContext("webgpu");
        if (!context) throw new Error("WebGPU canvas is unavailable");
        await checked(owner, () => context.configure({ device, format, usage: usage() }), () => context.unconfigure());
        surfaces.set(next, { owner, target, context });
      } catch (error) {
        target.drop();
        throw error;
      }
    } else throw new Error("unknown graphics operation");
    owner.refs++;
    return next++;
  }
  // Error scopes and resource lifetimes are shared by all workers of this page.
  let pending = Promise.resolve();
  function run(request: PageRequest) {
    const result = pending.then(() => perform(request));
    pending = result.then(() => {}, () => {});
    return result.catch((reason) => {
      const address = request.args[0];
      if (address <= 0 || address + 512 > memory.buffer.byteLength) throw new RangeError("invalid error buffer");
      const bytes = new Uint8Array(512);
      const text = reason instanceof Error ? reason.message : String(reason);
      const { written } = new TextEncoder().encodeInto(text, bytes.subarray(0, 511));
      new Uint8Array(memory.buffer, address, written + 1).set(bytes.subarray(0, written + 1));
      return request.operation === "ready" ? -1 : 0;
    });
  }
  return { run, close };
}

function displayLock() {
  let requests = 0;
  let active = true;
  let closed = false;
  let lock: WakeLockSentinel | undefined;
  let pending = Promise.resolve();
  const wanted = () => !closed && active && !document.hidden && requests > 0;
  const release = async () => {
    const held = lock;
    lock = undefined;
    if (held && !held.released) await held.release().catch(() => {});
  };
  async function update() {
    if (!wanted()) {
      await release();
      return true;
    }
    if (lock && !lock.released) return true;
    try {
      const acquired = await navigator.wakeLock.request("screen");
      if (!wanted()) {
        await acquired.release();
        return !closed;
      }
      if (acquired.released) return false;
      lock = acquired;
      acquired.addEventListener("release", () => {
        if (lock === acquired) lock = undefined;
      }, { once: true });
      return true;
    } catch {
      return false;
    }
  }
  function run(operation: string, value = 0) {
    const result = pending.then(async () => {
      if (closed) return 0;
      if (operation === "screen_awake") return Number(!!lock && !lock.released);
      if (operation === "screen_active") active = !!value;
      if (operation === "screen_release" && requests) requests--;
      if (operation === "screen_acquire") {
        if (!navigator.wakeLock) return 0;
        requests++;
      }
      const ok = await update();
      if (!ok && operation === "screen_acquire") requests--;
      return Number(ok);
    });
    pending = result.then(() => {});
    return result;
  }
  const visibility = () => { void run("visibility"); };
  document.addEventListener("visibilitychange", visibility);
  return { run, close() {
    closed = true;
    document.removeEventListener("visibilitychange", visibility);
    void release();
  } };
}

function pageGraphics(memory: WebAssembly.Memory, module: WebAssembly.Module) {
  const clipboard = WebAssembly.Module.imports(module).some((item) => item.module === "hilen_ui" && item.name === "events_copy");
  const access = browserAccess(memory);
  const ui = pageUI(memory, (address) => readString(memory, address));
  const media = browserMedia(access.file, ui.addImage, (address) => readString(memory, address), access.string);
  const windows = pageWindows(memory, clipboard, access, media.close);
  const gpu = pageGPU(memory, windows);
  const display = displayLock();
  return { close() {
    display.close();
    ui.close();
    gpu.close();
    windows.close();
  }, async receive(request: PageRequest) {
    const status = new Int32Array(request.reply, 0, 1);
    try {
      const input = request.operation.startsWith("events_");
      if (request.operation === "screen_active") windows.run(request);
      const result = request.operation.startsWith("screen_") ? await display.run(request.operation, request.args[0])
        : request.service === "ui" && media.handles(request.operation) ? await media.run(request.operation, request.args)
        : request.service === "ui" && !input ? await ui.run(request.operation, request.args)
        : request.service === "gpu" ? await gpu.run(request) : await windows.run(request);
      new Float64Array(request.reply, 8)[0] = result;
      Atomics.store(status, 0, 1);
    } catch (error) {
      console.error(error);
      Atomics.store(status, 0, -1);
    } finally {
      Atomics.notify(status, 0);
    }
  } };
}

export async function runThread(start: Start, post: (message: Message) => void) {
  const { module, memory, counters, processors, thread } = start;
  let exports: Record<string, Call> = {};
  const exit = (code: number) => post({ order: Atomics.add(counters, ORDER, 1), exit: code });
  try {
    const imports = WebAssembly.Module.imports(module);
    const instance = new WebAssembly.Instance(module, {
      env: { memory },
      hilen_window: pageImports(post, "window", imports),
      hilen_gpu: pageImports(post, "gpu", imports),
      hilen_ui: pageImports(post, "ui", imports),
      hilen_file: typeof WorkerGlobalScope === "undefined" ? { info: () => -1, read: () => -1 } : pageImports(post, "file", imports),
      hilen: {
        ...taskStacks(() => exports),
        processors: () => processors,
        zone: (stamp: number) => -60 * new Date(stamp).getTimezoneOffset(),
        local_time: localTime,
      },
      wasi: {
        "thread-spawn": (argument: number) => {
          const id = Atomics.add(counters, THREADS, 1) + 1;
          post({ thread: { id, argument } });
          return id;
        },
      },
      wasi_snapshot_preview1: systemCalls(start, post),
    });
    exports = instance.exports as Record<string, Call>;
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
type Program = { file: string; words: string[]; report: boolean };

function showLines() {
  const files = [1, 2].map(() => ({ decoder: new TextDecoder(), rest: "" }));
  return (file: number, bytes: Uint8Array) => {
    const state = files[file === 2 ? 1 : 0];
    const lines = (state.rest + state.decoder.decode(bytes, { stream: true })).split("\n");
    state.rest = lines.pop()!;
    for (const line of lines) (file === 2 ? console.error : console.log)(line);
  };
}

function reporter() {
  type Report = { path: string; chunks: Uint8Array[]; size: number };
  const limit = 64 * 1024;
  let pending: Report[] = [];
  let sending = false;

  async function send() {
    sending = true;
    while (pending.length) {
      const batch = pending;
      pending = [];
      for (const { path, chunks, size } of batch) {
        let body = chunks[0];
        if (chunks.length > 1) {
          body = new Uint8Array(size);
          let offset = 0;
          for (const chunk of chunks) {
            body.set(chunk, offset);
            offset += chunk.length;
          }
        }
        await fetch(path, { method: "POST", body: body as BodyInit }).catch(() => {});
      }
    }
    sending = false;
  }

  return (path: string, body?: Uint8Array) => {
    const last = pending.at(-1);
    if (body && last?.path === path && last.size + body.length <= limit) {
      last.chunks.push(body);
      last.size += body.length;
    } else {
      pending.push({ path, chunks: body ? [body] : [], size: body?.length ?? 0 });
    }
    if (!sending) void send();
  };
}

async function openPage() {
  const tell = (text: string) => {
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
  const program: Program = JSON.parse(document.getElementById("hilen")!.textContent!);
  const module = await WebAssembly.compileStreaming(fetch(encodeURIComponent(program.file)));
  const shared = prepare(module, program.words, navigator.hardwareConcurrency);
  const workers: Worker[] = [];
  const graphics = pageGraphics(shared.memory, module);
  let stopped = false;
  const stop = () => {
    stopped = true;
    window.removeEventListener("pagehide", hide);
    for (const worker of workers) worker.terminate();
    graphics.close();
  };
  const hide = (event: PageTransitionEvent) => {
    if (!event.persisted) stop();
  };
  window.addEventListener("pagehide", hide);
  const show = showLines();
  const report = reporter();
  const receive = inOrder((output) => {
    if ("exit" in output) {
      stop();
      if (program.report) report(`exit/${output.exit}`);
      return;
    }
    show(output.file, output.bytes);
    if (program.report) report(`output/${output.file}`, output.bytes);
  });
  // A worker that waits on a lock cannot start another one, so the page does.
  const startWorker = (start: Start) => {
    const worker = new Worker(import.meta.url, { type: "module" });
    workers.push(worker);
    worker.onerror = () => {
      if (stopped) return;
      stop();
      if (program.report) report("exit/1");
    };
    worker.onmessage = ({ data }: MessageEvent<Message>) => {
      if (stopped) return;
      if ("thread" in data) startWorker({ ...shared, thread: data.thread });
      else if ("operation" in data) graphics.receive(data);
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
  onmessage = ({ data }: MessageEvent<Start>) => runThread(data, (message) => postMessage(message));
}
