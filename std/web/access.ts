export function browserAccess(memory: WebAssembly.Memory) {
  const files = new Map<string, File>();
  const encoder = new TextEncoder();
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let cancel: (() => void) | undefined;

  function add(file: File) {
    const name = file.name.replace(/[\\/\0]/g, "_");
    const path = "/selected/" + crypto.randomUUID() + "/" + name;
    if (encoder.encode(path).length >= 4096) throw new Error("file name too long");
    files.set(path, file);
    return path;
  }

  function string(address: number, capacity: number, value: string) {
    const data = encoder.encode(value + "\0");
    if (address <= 0 || data.length > capacity || address + capacity > memory.buffer.byteLength) {
      throw new RangeError("invalid file or clipboard result");
    }
    new Uint8Array(memory.buffer, address, capacity).set(data);
  }

  function choose() {
    if (cancel) throw new Error("a file picker is already open");
    if (!navigator.userActivation.isActive) throw new Error("file selection needs a user action");
    const input = document.createElement("input");
    input.type = "file";
    input.hidden = true;
    document.body.append(input);
    return new Promise<File>((resolve, reject) => {
      const finish = (file?: File, reason = "file selection cancelled") => {
        cancel = undefined;
        input.onchange = input.oncancel = null;
        input.remove();
        if (file) resolve(file);
        else reject(new Error(reason));
      };
      cancel = () => finish();
      input.oncancel = cancel;
      input.onchange = () => finish(input.files?.[0]);
      try {
        input.click();
      } catch {
        finish(undefined, "file selection denied");
      }
    });
  }

  async function pick(out: number, size: number, error: number, capacity: number) {
    try {
      const file = await choose();
      string(out, size, add(file));
      return 1;
    } catch (reason) {
      string(error, capacity, reason instanceof Error ? reason.message : "cannot choose file");
      return 0;
    }
  }

  async function copy(address: number, count: number, image: number, error: number, capacity: number) {
    try {
      if (!navigator.clipboard) throw new Error("clipboard unavailable");
      if (count && !address) throw new Error("invalid clipboard data");
      const data = new Uint8Array(memory.buffer, address, count).slice();
      if (image) {
        if (!navigator.clipboard.write || !globalThis.ClipboardItem) throw new Error("image clipboard unavailable");
        const blob = new Blob([data], { type: "image/png" });
        await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
      } else {
        await navigator.clipboard.writeText(decoder.decode(data));
      }
      return 1;
    } catch (reason) {
      const message = reason instanceof DOMException && reason.name === "NotAllowedError" ? "clipboard write denied"
        : reason instanceof Error && reason.message.endsWith("unavailable") ? reason.message : "cannot write clipboard";
      string(error, capacity, message);
      return 0;
    }
  }

  async function read(operation: string, [address, length, offset, out, count]: number[]) {
    try {
      const path = decoder.decode(new Uint8Array(memory.buffer, address, length).slice());
      const file = files.get(path);
      if (!file) return -1;
      if (operation === "info") return offset ? file.lastModified : file.size;
      if (operation !== "read" || !Number.isSafeInteger(offset) || offset < 0 || count < 0 || offset > file.size) return -1;
      const size = Math.min(file.size - offset, count);
      if (size && (out <= 0 || out + size > memory.buffer.byteLength)) return -1;
      const chunk = 1024 * 1024;
      for (let i = 0; i < size; i += chunk) {
        const part = file.slice(offset + i, offset + Math.min(size, i + chunk));
        const data = await part.arrayBuffer();
        if (files.get(path) !== file || data.byteLength !== part.size) return -1;
        new Uint8Array(memory.buffer, out + i, data.byteLength).set(new Uint8Array(data));
      }
      return size;
    } catch {
      return -1;
    }
  }

  return { add, string, pick, copy, read, file(path: string) { return files.get(path); }, release(path: string) { files.delete(path); }, close() {
    cancel?.();
    files.clear();
  } };
}
