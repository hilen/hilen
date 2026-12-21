type Paint = OffscreenCanvasRenderingContext2D;
type Bitmap = OffscreenCanvas | HTMLImageElement;
type Layer = { parent: Paint; opacity: number; depth: number };
type Drawing = { ctx: Paint; depth: number; layers: Layer[]; path: Outline };
type ColorStop = { at: number; channels: number[] };
type Ramp = { capacity: number; stops: ColorStop[] };
type BrowserCall = (...values: number[]) => number | void | Promise<number>;
type BrowserFont = { data: Uint8Array; face: FontFace; family: string; covers: (code: number) => boolean };
type FontRuns = { grid: boolean; spans: { start: number; end: number; weight: number; font?: BrowserFont }[] };

// Canvas exposes the final glyph, including automatic fallback. Read the supplied face for base coverage.
function fontMetadata(data: Uint8Array) {
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const u16 = (at: number) => view.getUint16(at);
  const u32 = (at: number) => view.getUint32(at);
  const tables = new Map<number, number>();
  for (let i = 0; i < u16(4); i++) {
    const at = 12 + i * 16;
    tables.set(u32(at), u32(at + 8));
  }
  const names = tables.get(0x6e616d65);
  let family = "";
  if (names) for (let i = 0; i < u16(names + 2); i++) {
    const at = names + 6 + i * 12;
    if (u16(at + 6) !== 1 || (u16(at) !== 3 && u16(at) !== 0)) continue;
    const start = names + u16(names + 4) + u16(at + 10);
    family = new TextDecoder("utf-16be").decode(data.subarray(start, start + u16(at + 8)));
    if (u16(at + 4) === 0x409) break;
  }
  const map = tables.get(0x636d6170);
  if (!map) throw new Error("font has no character map");
  let bmp = 0, full = 0;
  for (let i = 0; i < u16(map + 2); i++) {
    const record = map + 4 + 8 * i;
    if (u16(record) !== 0 && u16(record) !== 3) continue;
    const at = map + u32(record + 4);
    if (u16(at) === 4) bmp = at;
    if (u16(at) === 12) full = at;
  }
  function covers(code: number) {
    if (full) {
      let low = 0, high = u32(full + 12);
      while (low < high) {
        const mid = Math.floor((low + high) / 2), at = full + 16 + mid * 12;
        if (code > u32(at + 4)) low = mid + 1;
        else if (code < u32(at)) high = mid;
        else return u32(at + 8) + code - u32(at) !== 0;
      }
      return false;
    }
    if (!bmp || code > 65535) return false;
    const size = u16(bmp + 6);
    for (let i = 0; i < size; i += 2) {
      const at = bmp + 14 + i;
      if (code > u16(at)) continue;
      const start = u16(at + size + 2);
      if (code < start) return false;
      const delta = u16(at + size * 2 + 2);
      const range = at + size * 3 + 2;
      if (!u16(range)) return ((code + delta) & 65535) !== 0;
      const glyph = u16(range + u16(range) + (code - start) * 2);
      return glyph !== 0 && ((glyph + delta) & 65535) !== 0;
    }
    return false;
  }
  return { family, covers };
}

const rgba = (r: number, g: number, b: number, a: number) => `rgba(${r * 255},${g * 255},${b * 255},${a})`;
const ink = (color: number) => "#" + (color & 0xffffff).toString(16).padStart(6, "0");
const fitsBitmap = (w: number, h: number) => w > 0 && h > 0 && w <= 32767 && h <= 32767 && w * h <= 67108864;

function bitmap(w: number, h: number) {
  const ctx = new OffscreenCanvas(w, h).getContext("2d", { willReadFrequently: true });
  if (!ctx) throw new Error("cannot create a drawing context");
  return ctx;
}

class Outline {
  path = new Path2D();
  left = Infinity;
  top = Infinity;
  right = -Infinity;
  bottom = -Infinity;

  include(x: number, y: number) {
    this.left = Math.min(this.left, x);
    this.top = Math.min(this.top, y);
    this.right = Math.max(this.right, x);
    this.bottom = Math.max(this.bottom, y);
  }
}

function finish(d: Drawing, style: string | CanvasPattern, width: number, cap: number, join: number, even: number) {
  const c = d.ctx;
  const { path } = d.path;
  d.path = new Outline();
  c.save();
  if (width > 0) {
    c.lineWidth = width;
    c.lineCap = cap === 1 ? "round" : cap === 2 ? "square" : "butt";
    c.lineJoin = join === 1 ? "round" : join === 2 ? "bevel" : "miter";
    c.strokeStyle = style;
    c.stroke(path);
  } else {
    c.fillStyle = style;
    c.fill(path, even ? "evenodd" : "nonzero");
  }
  c.restore();
}

function grainHash(input: number) {
  const state = (Math.imul(input, 747796405) + 2891336453) >>> 0;
  const word = Math.imul((state >>> ((state >>> 28) + 4)) ^ state, 277803737);
  return ((word >>> 22) ^ word) >>> 0;
}

function pathRamp(d: Drawing, stops: ColorStop[], kind: number, x: number, y: number, u: number, v: number,
    grain: number, width: number, cap: number, join: number, even: number) {
  const { ctx: c, path } = d;
  const matrix = c.getTransform();
  const pad = width * (join === 0 ? c.miterLimit : 1);
  const left = Math.max(0, Math.floor((path.left - pad) * matrix.a + matrix.e));
  const top = Math.max(0, Math.floor((path.top - pad) * matrix.d + matrix.f));
  const w = Math.min(c.canvas.width, Math.ceil((path.right + pad) * matrix.a + matrix.e)) - left;
  const h = Math.min(c.canvas.height, Math.ceil((path.bottom + pad) * matrix.d + matrix.f)) - top;
  if (stops.length < 2 || !fitsBitmap(w, h)) {
    d.path = new Outline();
    return;
  }
  const tile = bitmap(w, h);
  const pixels = tile.createImageData(w, h);
  const ax = u - x, ay = v - y;
  const length = Math.max(1e-9, ax * ax + ay * ay);
  for (let j = 0; j < h; j++) {
    const py = (top + j + 0.5 - matrix.f) / matrix.d;
    const dy = py - y;
    for (let i = 0; i < w; i++) {
      const px = (left + i + 0.5 - matrix.e) / matrix.a;
      const dx = px - x;
      let sx = Math.floor(px * 4), sy = Math.floor(py * 4);
      let t = (dx * ax + dy * ay) / length;
      if (kind === 1) t = Math.hypot(dx, dy) / Math.max(1e-9, u);
      if (kind === 2) {
        const angle = Math.atan2(dy, dx);
        const turns = angle * u / (2 * Math.PI);
        t = Math.abs((turns - Math.floor(turns)) * 2 - 1);
        sx = Math.floor(angle * 1000);
        sy = 0;
      }
      const light = grain ? 1 + grain * ((grainHash(sx ^ grainHash(sy)) & 65535) / 65535 - 0.5) : 1;
      let lo = 1, hi = stops.length - 1;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        if (t > stops[mid].at) lo = mid + 1;
        else hi = mid;
      }
      const a = stops[lo - 1], b = stops[lo];
      const k = Math.max(0, Math.min(1, (t - a.at) / Math.max(0.0001, b.at - a.at)));
      const index = (j * w + i) * 4;
      const alpha = a.channels[3] * (1 - k) + b.channels[3] * k;
      pixels.data[index + 3] = Math.round(alpha * 255);
      if (alpha > 0) for (let ch = 0; ch < 3; ch++) {
        const value = a.channels[ch] * (1 - k) + b.channels[ch] * k;
        pixels.data[index + ch] = 255 * light * value / alpha;
      }
    }
  }
  tile.putImageData(pixels, 0, 0);
  const pattern = c.createPattern(tile.canvas, "no-repeat")!;
  pattern.setTransform(matrix.inverse().translate(left, top));
  finish(d, pattern, width, cap, join, even);
}

function encodeQoi(frame: ImageData) {
  const bytes = new Uint8Array(22 + frame.width * frame.height * 5);
  const header = new DataView(bytes.buffer);
  bytes.set([113, 111, 105, 102]);
  header.setUint32(4, frame.width);
  header.setUint32(8, frame.height);
  bytes[12] = 4;
  const pixels = frame.data;
  let at = 14;
  for (let i = 0; i < pixels.length;) {
    bytes[at++] = 255;
    bytes.set(pixels.subarray(i, i + 4), at);
    at += 4;
    i += 4;
    let run = 0;
    while (run < 62 && i < pixels.length && pixels[i] === pixels[i - 4] && pixels[i + 1] === pixels[i - 3]
        && pixels[i + 2] === pixels[i - 2] && pixels[i + 3] === pixels[i - 1]) {
      run++;
      i += 4;
    }
    if (run) bytes[at++] = 191 + run;
  }
  bytes[at + 7] = 1;
  return bytes.subarray(0, at + 8);
}

function decodeQoi(bytes: Uint8Array) {
  const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (bytes.length < 22 || data.getUint32(0) !== 0x716f6966 || data.getBigUint64(bytes.length - 8) !== 1n ||
      (bytes[12] !== 3 && bytes[12] !== 4) || bytes[13] > 1) return;
  const w = data.getUint32(4), h = data.getUint32(8);
  if (!fitsBitmap(w, h) || w * h > (bytes.length - 22) * 62) return;
  const image = new ImageData(w, h);
  const cache = new Uint8Array(256);
  const p = new Uint8Array([0, 0, 0, 255]);
  let at = 14;
  for (let i = 0; i < image.data.length;) {
    if (at >= bytes.length - 8) return;
    const tag = bytes[at++];
    let run = 1;
    if (tag >= 254) {
      for (let j = 0; j < tag - 251; j++) p[j] = bytes[at++];
    } else if (tag < 64) p.set(cache.subarray(tag * 4, tag * 4 + 4));
    else if (tag < 128) {
      for (let j = 0; j < 3; j++) p[j] += ((tag >> (4 - j * 2)) & 3) - 2;
    } else if (tag < 192) {
      const green = (tag & 63) - 32, delta = bytes[at++];
      p[0] += green + (delta >> 4) - 8;
      p[1] += green;
      p[2] += green + (delta & 15) - 8;
    } else run = (tag & 63) + 1;
    cache.set(p, 4 * ((p[0] * 3 + p[1] * 5 + p[2] * 7 + p[3] * 11) % 64));
    if (i + run * 4 > image.data.length) return;
    while (run--) {
      image.data.set(p, i);
      i += 4;
    }
  }
  if (at === bytes.length - 8) return image;
}

export function pageUI(memory: WebAssembly.Memory, text: (address: number) => string) {
  let next = 1;
  let closed = false;
  const drawings = new Map<number, Drawing>();
  const ramps = new Map<number, Ramp>();
  const images = new Map<number, { source: Bitmap; refs: number }>();
  const runs = new Map<number, FontRuns>();
  const packed = new Map<number, Uint8Array>();
  const urls = new Set<string>();
  const drawing = (id: number) => {
    const value = drawings.get(id);
    if (!value) throw new Error("invalid canvas");
    return value;
  };
  const ctx = (id: number) => drawing(id).ctx;
  const image = (id: number) => {
    const value = images.get(id);
    if (!value) throw new Error("invalid image");
    return value;
  };
  function bytes(address: number, count: number) {
    if (address <= 0 || count < 0 || address + count > memory.buffer.byteLength) throw new RangeError("invalid image buffer");
    return new Uint8Array(memory.buffer, address, count);
  }
  function frame(id: number) {
    const c = ctx(id);
    return c.getImageData(0, 0, c.canvas.width, c.canvas.height);
  }
  function addImage(source: Bitmap) {
    if (closed || !fitsBitmap(source.width, source.height)) return 0;
    images.set(next, { source, refs: 1 });
    return next++;
  }
  function raw(data: ImageData) {
    const c = bitmap(data.width, data.height);
    c.putImageData(data, 0, 0);
    return addImage(c.canvas);
  }
  async function decode(data: Uint8Array<ArrayBuffer>) {
    const svg = /<svg[\s>]/i.test(new TextDecoder().decode(data.subarray(0, 1024)));
    const url = URL.createObjectURL(new Blob([data], { type: svg ? "image/svg+xml" : "application/octet-stream" }));
    urls.add(url);
    try {
      const picture = new Image();
      picture.src = url;
      await picture.decode();
      return addImage(picture);
    } catch {
      return 0;
    } finally {
      urls.delete(url);
      URL.revokeObjectURL(url);
    }
  }
  function translated(id: number, x: number, y: number) {
    const d = drawing(id);
    d.ctx.save();
    d.depth++;
    d.ctx.translate(x, y);
  }
  function endGroup(id: number) {
    const d = drawing(id);
    const layer = d.layers.at(-1);
    if (!layer || layer.depth !== d.depth) return;
    d.layers.pop();
    const child = d.ctx;
    d.ctx = layer.parent;
    d.ctx.save();
    d.ctx.resetTransform();
    d.ctx.globalAlpha = layer.opacity;
    d.ctx.drawImage(child.canvas, 0, 0);
    d.ctx.restore();
  }
  function sample(id: number, x: number, y: number, alpha: boolean) {
    const c = ctx(id);
    if (x < 0 || y < 0 || x >= c.canvas.width || y >= c.canvas.height) return -1;
    const [r, g, b, a] = c.getImageData(x, y, 1, 1).data;
    const channel = (v: number) => Math.round(v * a / 255);
    return alpha ? a : (channel(r) << 16) | (channel(g) << 8) | channel(b);
  }
  function blur(id: number, radius: number, outside?: number[]) {
    if (radius <= 0) return;
    const c = ctx(id);
    const { width, height } = c.canvas;
    const w = Math.max(1, width >> 2), h = Math.max(1, height >> 2);
    const half = bitmap(Math.max(1, width >> 1), Math.max(1, height >> 1));
    half.drawImage(c.canvas, 0, 0, half.canvas.width, half.canvas.height);
    const copy = bitmap(w, h);
    copy.drawImage(half.canvas, 0, 0, w, h);
    const image = copy.getImageData(0, 0, w, h);
    const sigma = Math.max(0.5, radius * c.getTransform().a / 4);
    const taps = Math.min(32, Math.ceil(3 * sigma));
    const weights = Array.from({ length: 2 * taps + 1 }, (_, i) => Math.exp(-0.5 * ((i - taps) / sigma) ** 2));
    const total = weights.reduce((sum, weight) => sum + weight, 0);
    const temp = new Uint8ClampedArray(image.data.length);
    for (let at = 0; at < image.data.length; at += 4) {
      for (let k = 0; k < 3; k++) image.data[at + k] *= image.data[at + 3] / 255;
    }
    for (const vertical of [false, true]) {
      const source = vertical ? temp : image.data, into = vertical ? image.data : temp;
      const length = vertical ? h : w, step = vertical ? w * 4 : 4;
      for (let base = 0; base < (vertical ? w : h); base++) {
        const start = vertical ? base * 4 : base * w * 4;
        for (let i = 0; i < length; i++) for (let ch = 0; ch < 4; ch++) {
          let sum = 0;
          for (let k = -taps; k <= taps; k++) {
            const pos = Math.min(length - 1, Math.max(0, i + k));
            const sample = outside && i + k >= length ? outside[ch] : source[start + pos * step + ch];
            sum += sample * weights[k + taps];
          }
          into[start + i * step + ch] = Math.round(sum / total);
        }
      }
    }
    for (let at = 0; at < image.data.length; at += 4) {
      if (image.data[at + 3]) for (let k = 0; k < 3; k++) image.data[at + k] *= 255 / image.data[at + 3];
    }
    copy.putImageData(image, 0, 0);
    c.save();
    c.resetTransform();
    c.imageSmoothingEnabled = true;
    c.drawImage(copy.canvas, 0, 0, width, height);
    c.restore();
  }
  function orient(c: Paint, w: number, h: number, fx: number, fy: number, nearest: number) {
    c.save();
    c.translate(fx ? w : 0, fy ? h : 0);
    c.scale(fx ? -1 : 1, fy ? -1 : 1);
    c.imageSmoothingEnabled = !nearest;
  }
  let measuring: Paint | undefined;
  const fonts: BrowserFont[] = [];
  const fallbacks: BrowserFont[] = [];
  let system = false, emoji = false;
  const encoder = new TextEncoder();
  const byteLength = (value: string) => encoder.encode(value).length;
  const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });
  async function loadFont(address: number, count: number) {
    if (!count) return;
    const data = bytes(address, count);
    const cached = fonts.find((font) => font.data.length === count && data.every((v, i) => font.data[i] === v));
    if (cached) return cached;
    const copy = data.slice();
    const meta = fontMetadata(copy);
    const face = await new FontFace("hilen" + next++, copy).load();
    if (closed) throw new Error("page closed");
    const font = { data: copy, face, ...meta };
    document.fonts.add(face);
    fonts.push(font);
    return font;
  }
  function browserGlyph(value: string, family: string) {
    const probe = bitmap(64, 64);
    probe.font = "36px " + family;
    const draw = (ch: string) => {
      probe.clearRect(0, 0, 64, 64);
      probe.fillText(ch, 2, 44);
      return probe.getImageData(0, 0, 64, 64).data;
    };
    const missing = draw("\u{10ffff}");
    return draw(value).some((v, i) => v !== missing[i]);
  }
  function layout(c: Paint, value: string, width: number, size: number, inset: number, tracking: number,
      pitch: number, wrap: number, words: number, weight: number, style: FontRuns, base?: BrowserFont) {
    const families = fallbacks.map((entry) => entry.face.family);
    if (emoji) families.push("emoji");
    if (system) families.push("system-ui");
    const css = (face: BrowserFont | undefined, bold: number) => {
      const first = face ? face.face.family : style.grid ? "monospace" : "system-ui";
      const numeric = bold > 1 ? bold : 400 + bold * 300;
      return Math.max(1, Math.min(1000, numeric)) + " " + size + "px " + [...new Set([first, ...families])].join(", ");
    };
    const display = (part: string, face?: BrowserFont) => {
      if (!face || system) return part;
      return Array.from(part, (ch) => {
        const code = ch.codePointAt(0)!;
        if (face.covers(code) || fallbacks.some((entry) => entry.covers(code))) return ch;
        if (/\p{Default_Ignorable_Code_Point}/u.test(ch) || (emoji && /\p{Extended_Pictographic}/u.test(ch))) return ch;
        return "□";
      }).join("");
    };
    c.font = css(base, weight);
    c.letterSpacing = tracking + "px";
    c.textAlign = "left";
    const metrics = c.measureText("Mg");
    const cell = c.measureText(" ").width;
    const rise = metrics.fontBoundingBoxAscent || size;
    const height = rise + (metrics.fontBoundingBoxDescent || size * 0.25);
    function pieces(line: string, offset: number) {
      const end = offset + byteLength(line);
      const points = [offset, end];
      for (const span of style.spans) {
        if (span.start > offset && span.start < end) points.push(span.start);
        if (span.end > offset && span.end < end) points.push(span.end);
      }
      points.sort((a, b) => a - b);
      const result: { value: string; start: number; end: number; font: string; width: number; face?: BrowserFont }[] = [];
      for (let i = 1; i < points.length; i++) {
        const start = points[i - 1], stop = points[i];
        if (start === stop) continue;
        const span = style.spans.find((run) => run.start <= start && start < run.end);
        const face = span ? span.font : base;
        const font = css(face, span?.weight ?? weight);
        const part = points.length === 2 ? line : new TextDecoder().decode(encoder.encode(line).subarray(start - offset, stop - offset));
        c.font = font;
        result.push({ value: part, start, end: stop, font, face, width: c.measureText(display(part, face)).width });
      }
      return result;
    }
    const measure = (line: string, offset: number) => pieces(line, offset).reduce((sum, part) => sum + part.width, 0);
    const rows: { parts: ReturnType<typeof pieces>; width: number; start: number; end: number; rtl: boolean }[] = [];
    let offset = 0;
    const push = (part: string) => {
      const start = offset;
      offset += byteLength(part);
      const fragments = pieces(part, start);
      const first = part.match(/\p{Letter}/u)?.[0] ?? "";
      const rtl = /[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff]/u.test(first);
      rows.push({ parts: fragments, width: fragments.reduce((sum, chunk) => sum + chunk.width, 0), start, end: offset, rtl });
    };
    for (const paragraph of value.split("\n")) {
      let line = "";
      if (wrap) {
        const chunks = words ? Array.from(graphemes.segment(paragraph), (segment) => segment.segment) : paragraph.split(/(?<=\s)/);
        for (const part of chunks) {
          if (line && measure(line + part, offset) > width - inset * 2) {
            push(line);
            line = "";
          }
          line += part;
        }
      } else line = paragraph;
      push(line);
      offset++;
    }
    function advance(row: typeof rows[number], byte: number) {
      let x = 0;
      for (const part of row.parts) {
        if (byte >= part.end) x += part.width;
        else if (byte > part.start) {
          c.font = part.font;
          x += c.measureText(display(prefix(part.value, byte - part.start), part.face)).width;
        }
      }
      return row.rtl ? row.width - x : x;
    }
    return { rows, rise, height, pitch: pitch > 0 ? pitch : height, cell, advance, display };
  }
  function prefix(value: string, end: number) {
    const data = encoder.encode(value);
    let at = Math.max(0, Math.min(end, data.length));
    while (at > 0 && (data[at] & 192) === 128) at--;
    return new TextDecoder().decode(data.subarray(0, at));
  }
  const calls: Record<string, BrowserCall> = {
    canvas_new(w, h, width, height) {
      if (!fitsBitmap(w, h) || !(width > 0 && height > 0)) return 0;
      const c = bitmap(w, h);
      c.fillStyle = "#f5f5fc";
      c.fillRect(0, 0, w, h);
      c.scale(w / width, h / height);
      drawings.set(next, { ctx: c, depth: 0, layers: [], path: new Outline() });
      return next++;
    },
    canvas_drop(id) { drawings.delete(id); },
    canvas_extent(id, y) { return y ? ctx(id).canvas.height : ctx(id).canvas.width; },
    canvas_rgb(id, x, y) { return sample(id, x, y, false); },
    canvas_alpha(id, x, y) { return sample(id, x, y, true); },
    canvas_translate: translated,
    canvas_clip(id, x, y, w, h) {
      translated(id, x, y);
      const c = ctx(id);
      c.beginPath();
      c.rect(0, 0, w, h);
      c.clip();
    },
    canvas_scale(id, factor) { if (factor > 0) ctx(id).scale(factor, factor); },
    canvas_vertex(id, x, y, first) {
      const outline = drawing(id).path;
      outline.include(x, y);
      if (first) outline.path.moveTo(x, y);
      else outline.path.lineTo(x, y);
    },
    canvas_polygon(id, r, g, b, a) { finish(drawing(id), rgba(r, g, b, a), 0, 0, 0, 0); },
    path_curve(id, x1, y1, x2, y2, x, y) {
      const outline = drawing(id).path;
      outline.include(x1, y1);
      outline.include(x2, y2);
      outline.include(x, y);
      outline.path.bezierCurveTo(x1, y1, x2, y2, x, y);
    },
    path_circle(id, x, y, radius) {
      const outline = drawing(id).path;
      outline.include(x - radius, y - radius);
      outline.include(x + radius, y + radius);
      outline.path.moveTo(x + radius, y);
      outline.path.arc(x, y, radius, 0, 2 * Math.PI);
      outline.path.closePath();
    },
    path_close(id) { drawing(id).path.path.closePath(); },
    path_finish(id, width, cap, join, even, r, g, b, a) {
      finish(drawing(id), rgba(r, g, b, a), width, cap, join, even);
    },
    ramp_new(capacity) {
      if (capacity < 2 || capacity > 65536) return 0;
      ramps.set(next, { capacity, stops: [] });
      return next++;
    },
    ramp_stop(key, at, r, g, b, a) {
      const ramp = ramps.get(key);
      if (!ramp || ramp.stops.length >= ramp.capacity) throw new Error("invalid gradient stop");
      ramp.stops.push({ at, channels: [r * a, g * a, b * a, a] });
    },
    ramp_draw(id, key, kind, x, y, u, v, grain, width, cap, join, even) {
      const ramp = ramps.get(key);
      if (!ramp) throw new Error("invalid path gradient");
      ramps.delete(key);
      pathRamp(drawing(id), ramp.stops, kind, x, y, u, v, grain, width, cap, join, even);
    },
    canvas_clear(id, w, h) { ctx(id).clearRect(0, 0, w, h); },
    canvas_fill(id, w, h, r, g, b, a) {
      const c = ctx(id);
      c.fillStyle = rgba(r, g, b, a);
      c.fillRect(0, 0, w, h);
    },
    canvas_shape(id, w, h, tl, tr, bl, br, border, r, g, b, a) {
      const c = ctx(id);
      const corners = [tl, tr, br, bl].map((v) => Math.max(0, Math.min(v, w / 2, h / 2)));
      c.beginPath();
      c.roundRect(0, 0, w, h, corners);
      c.clip();
      if (border > 0 && a > 0) {
        const inner = new Path2D();
        if (2 * border < Math.min(w, h)) {
          inner.roundRect(border, border, w - 2 * border, h - 2 * border, corners.map((v) => Math.max(0, v - border)));
        }
        const band = new Path2D(inner);
        band.rect(0, 0, w, h);
        c.fillStyle = rgba(r, g, b, a);
        c.fill(band, "evenodd");
        c.clip(inner);
      }
    },
    canvas_gradient(id, w, h, r, g, b, a, r2, g2, b2, a2, angle, radial, x, y, stop) {
      const c = ctx(id);
      if (!a) [r, g, b] = [r2, g2, b2];
      if (!a2) [r2, g2, b2] = [r, g, b];
      const theta = angle * Math.PI / 180;
      const dx = Math.sin(theta), dy = -Math.cos(theta);
      const length = w * Math.abs(dx) + h * Math.abs(dy);
      const sx = (w - dx * length) / 2, sy = (h - dy * length) / 2;
      const span = Math.max(0.001, stop);
      c.save();
      c.beginPath();
      c.rect(0, 0, w, h);
      if (radial) {
        c.translate(w * x, h * y);
        c.scale(w * Math.max(x, 1 - x), h * Math.max(y, 1 - y));
      }
      const ramp = radial ? c.createRadialGradient(0, 0, 0, 0, 0, Math.SQRT2 * span)
        : c.createLinearGradient(sx, sy, sx + dx * length * span, sy + dy * length * span);
      ramp.addColorStop(0, rgba(r, g, b, a));
      ramp.addColorStop(1, rgba(r2, g2, b2, a2));
      c.fillStyle = ramp;
      c.fill();
      c.restore();
    },
    canvas_opacity(id, opacity, group) {
      const d = drawing(id);
      if (!group) {
        d.ctx.globalAlpha = opacity;
        return;
      }
      const parent = d.ctx;
      d.layers.push({ parent, opacity, depth: d.depth });
      d.ctx = bitmap(parent.canvas.width, parent.canvas.height);
      d.ctx.setTransform(parent.getTransform());
    },
    canvas_end_group: endGroup,
    canvas_restore(id) {
      const d = drawing(id);
      endGroup(id);
      if (d.depth > 0) {
        d.ctx.restore();
        d.depth--;
      }
    },
    exclude_shadow(id, x, y, w, h, radius, blur, a) {
      translated(id, 0, 0);
      if (a < 0.004 || blur <= 0) return;
      const c = ctx(id);
      const edge = 2 * blur * Math.sin(Math.asin(1 - 0.008 / a) / 3);
      c.beginPath();
      c.rect(-65536, -65536, 131072, 131072);
      c.roundRect(x - edge, y - edge, w + edge * 2, h + edge * 2, Math.max(0, radius + edge));
      c.clip("evenodd");
    },
    canvas_shadow(id, w, h, radius, x, y, radiusBlur, r, g, b, a) {
      if (radiusBlur <= 0 || a <= 0) return;
      const c = ctx(id);
      const m = c.getTransform();
      const left = Math.max(0, Math.floor(m.e + (x - radiusBlur) * m.a));
      const top = Math.max(0, Math.floor(m.f + (y - radiusBlur) * m.d));
      const width = Math.min(c.canvas.width, Math.ceil(m.e + (x + w + radiusBlur) * m.a)) - left;
      const height = Math.min(c.canvas.height, Math.ceil(m.f + (y + h + radiusBlur) * m.d)) - top;
      if (!fitsBitmap(width, height)) return;
      const shadow = bitmap(width, height);
      const pixels = shadow.createImageData(width, height);
      for (let j = 0; j < height; j++) for (let i = 0; i < width; i++) {
        const dx = Math.abs((i + left + 0.5 - m.e) / m.a - x - w / 2) - w / 2 + radius;
        const dy = Math.abs((j + top + 0.5 - m.f) / m.d - y - h / 2) - h / 2 + radius;
        const distance = Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) + Math.min(Math.max(dx, dy), 0) - radius;
        const t = Math.max(0, Math.min(1, (radiusBlur - distance) / (2 * radiusBlur)));
        const at = (j * width + i) * 4;
        pixels.data[at] = r * 255;
        pixels.data[at + 1] = g * 255;
        pixels.data[at + 2] = b * 255;
        pixels.data[at + 3] = 255 * a * t * t * (3 - 2 * t);
      }
      shadow.putImageData(pixels, 0, 0);
      c.save();
      c.beginPath();
      c.resetTransform();
      c.rect(0, 0, c.canvas.width, c.canvas.height);
      c.setTransform(m);
      c.roundRect(0, 0, w, h, Math.max(0, radius));
      c.clip("evenodd");
      c.resetTransform();
      c.drawImage(shadow.canvas, left, top);
      c.restore();
    },
    canvas_blur(id, radius) { blur(id, radius); },
    canvas_blur_in_frame(id, radius, r, g, b) { blur(id, radius, [r * 255, g * 255, b * 255, 255]); },
    image_new(address, count) { return count > 0 ? decode(bytes(address, count).slice()) : 0; },
    image_raw(address, count, w, h) {
      if (!fitsBitmap(w, h) || count !== w * h * 4) return 0;
      return raw(new ImageData(new Uint8ClampedArray(bytes(address, count)), w, h));
    },
    image_dimension(id, y) { return y ? image(id).source.height : image(id).source.width; },
    image_retain(id) { image(id).refs++; },
    image_drop(id) { if (images.has(id) && --image(id).refs === 0) images.delete(id); },
    canvas_image(id, key, w, h, fx, fy, nearest, tint) {
      const c = ctx(id);
      let source = image(key).source;
      if (tint >= 0) {
        const mask = bitmap(source.width, source.height);
        mask.drawImage(source, 0, 0);
        mask.globalCompositeOperation = "source-in";
        mask.fillStyle = ink(tint);
        mask.fillRect(0, 0, source.width, source.height);
        source = mask.canvas;
      }
      orient(c, w, h, fx, fy, nearest);
      c.drawImage(source, 0, 0, w, h);
      c.restore();
    },
    canvas_cut(id, key, w, h, vertical, start, end, fx, fy, nearest) {
      const c = ctx(id), source = image(key).source;
      const length = vertical ? h : w, pixels = vertical ? source.height : source.width;
      const unit = vertical ? w / source.width : h / source.height;
      start = Math.max(0, Math.min(start, pixels));
      end = Math.max(0, Math.min(end, pixels - start));
      const fit = Math.min(unit, length / (start + end));
      const from = [0, start, pixels - end, pixels], to = [0, start * fit, length - end * fit, length];
      orient(c, w, h, fx, fy, nearest);
      for (let i = 0; i < 3; i++) {
        const src = from[i + 1] - from[i], dst = to[i + 1] - to[i];
        if (src <= 0 || dst <= 0) continue;
        if (vertical) c.drawImage(source, 0, from[i], source.width, src, 0, to[i], w, dst);
        else c.drawImage(source, from[i], 0, src, source.height, to[i], 0, dst, h);
      }
      c.restore();
    },
    canvas_repeat(id, key, w, h, period) {
      if (!(period > 0)) return;
      const c = ctx(id), source = image(key).source;
      const pattern = c.createPattern(source, "repeat");
      if (!pattern) return;
      pattern.setTransform(new DOMMatrix().translate(w / 2, h / 2).scale(period / source.width, period / source.height));
      c.fillStyle = pattern;
      c.fillRect(0, 0, w, h);
    },
    batch(id, address, count, triangle, ax, ay, bx, by, cx, cy, r, g, b) {
      const c = ctx(id);
      const rects = new Float32Array(memory.buffer, address, count * 7);
      c.save();
      for (let i = 0; i < rects.length; i += 7) {
        c.fillStyle = rgba(rects[i + 4], rects[i + 5], rects[i + 6], 1);
        c.fillRect(rects[i], rects[i + 1], rects[i + 2], rects[i + 3]);
      }
      if (triangle) {
        c.fillStyle = rgba(r, g, b, 1);
        c.beginPath();
        c.moveTo(ax, ay);
        c.lineTo(bx, by);
        c.lineTo(cx, cy);
        c.fill();
      }
      c.restore();
    },
    async pack(id, format, size) {
      const canvas = ctx(id).canvas;
      const type = format === 2 ? "image/jpeg" : "image/png";
      const data = format === 1 ? encodeQoi(frame(id)) : new Uint8Array(await (await canvas.convertToBlob({ type })).arrayBuffer());
      if (closed) return 0;
      let encoded = data;
      if (format < 2) {
        let binary = "";
        for (let i = 0; i < data.length; i += 16384) binary += String.fromCharCode(...data.subarray(i, i + 16384));
        encoded = new TextEncoder().encode(btoa(binary));
      }
      new DataView(memory.buffer).setUint32(size, encoded.length, true);
      packed.set(next, encoded);
      return next++;
    },
    copy(id, address, count) {
      const data = packed.get(id);
      packed.delete(id);
      if (!data || count !== data.length) throw new RangeError("wrong picture size");
      if (address) bytes(address, count).set(data);
    },
    pixels(id, address, count) {
      const src = frame(id).data;
      if (count !== src.length) throw new RangeError("wrong frame size");
      const dst = bytes(address, count);
      for (let i = 0; i < count; i += 4) {
        const a = src[i + 3];
        dst[i] = Math.round(src[i + 2] * a / 255);
        dst[i + 1] = Math.round(src[i + 1] * a / 255);
        dst[i + 2] = Math.round(src[i] * a / 255);
        dst[i + 3] = a;
      }
    },
    picture_unpack(address, count, qoi) {
      try {
        const data = Uint8Array.from(atob(new TextDecoder().decode(bytes(address, count).slice())), (ch) => ch.charCodeAt(0));
        if (!qoi) return decode(data);
        const pixels = decodeQoi(data);
        return pixels ? raw(pixels) : 0;
      } catch {
        return 0;
      }
    },
    canvas_near(first, second, tolerance) {
      const a = frame(first), b = frame(second);
      if (a.width !== b.width || a.height !== b.height) return 0;
      return Number(a.data.every((value, i) => Math.abs(value - b.data[i]) <= tolerance));
    },
    async font_fallback(address, count) {
      if (!count) {
        fallbacks.length = 0;
        return 1;
      }
      try {
        const face = await loadFont(address, count);
        if (!face) return 0;
        if (!fallbacks.includes(face)) fallbacks.push(face);
        return 1;
      } catch {
        return 0;
      }
    },
    system_fallback(enabled) { system = !!enabled; },
    emoji_fallback(enabled) {
      if (enabled && !browserGlyph("😀", "emoji")) return 0;
      emoji = !!enabled;
      return 1;
    },
    async font_info(address, count, value, byte, field, out, capacity) {
      const data = encoder.encode(text(value));
      let result = "";
      if (byte >= 0 && byte < data.length && (data[byte] & 192) !== 128) {
        const code = new TextDecoder().decode(data.subarray(byte, byte + 4)).codePointAt(0)!;
        const symbol = String.fromCodePoint(code);
        const base = await loadFont(address, count);
        if (base ? base.covers(code) : browserGlyph(symbol, "system-ui")) {
          if (field === 0) result = "base";
        } else {
          const fallback = fallbacks.find((entry) => entry.covers(code));
          const generic = emoji && /\p{Extended_Pictographic}/u.test(symbol) ? "emoji" : system ? "system-ui" : "";
          const family = fallback ? fallback.family || fallback.face.family : generic && browserGlyph(symbol, generic) ? generic : "";
          if (family) result = ["", fallback ? family : "system " + family, family, "covered"][field] ?? "";
        }
      }
      const copy = new Uint8Array(capacity);
      encoder.encodeInto(result, copy.subarray(0, capacity - 1));
      bytes(out, capacity).set(copy);
      return 0;
    },
    runs_new(grid) {
      runs.set(next, { grid: !!grid, spans: [] });
      return next++;
    },
    runs_drop(id) { runs.delete(id); },
    async runs_add(id, start, end, address, count, weight) {
      const font = await loadFont(address, count);
      runs.get(id)!.spans.push({ start, end, weight, font });
      return 0;
    },
    runs_room() { throw new Error("inline text objects are unavailable in a browser"); },
    runs_glyph() { throw new Error("explicit glyph indices are unavailable in a browser"); },
    async text_metric(value, data, count, w, size, inset, tracking, pitch, wrap, words, weight, metric, key, byte) {
      const c = measuring ??= bitmap(1, 1);
      const style = runs.get(key)!;
      const base = await loadFont(data, count);
      const { rows, height, pitch: step, rise, advance, cell } = layout(c, text(value), w, size, inset, tracking, pitch, wrap, words, weight, style, base);
      const line = rows[byte];
      const width = rows.reduce((max, row) => Math.max(max, row.width), 0);
      const offset = rows.find((row) => row.start <= byte && byte <= row.end);
      const x = offset ? advance(offset, byte) : 0;
      return [width + inset, step * rows.length, rows.length, step, cell,
        advance(rows[0], byte), line?.width ?? 0, line?.start ?? 0, line?.end ?? 0,
        byte * step, rise, byte * step, step, x, height][metric] ?? -1;
    },
    canvas_text(id, value, size, w, h, button) {
      const c = ctx(id);
      c.save();
      c.font = size + "px system-ui";
      c.textBaseline = "middle";
      c.textAlign = "center";
      c.fillStyle = button ? "#fff" : "#17142e";
      c.fillText(text(value), w / 2, h / 2);
      c.restore();
    },
    async canvas_type(id, value, data, count, w, h, size, inset, tracking, pitch, align, color, top, wrap, words,
        weight, start, end, key, pass, spread) {
      if (color < 0) {
        translated(id, 0, 0);
        calls.canvas_opacity(id, ctx(id).globalAlpha, 1);
      }
      const c = ctx(id);
      const style = runs.get(key)!;
      c.save();
      try {
        const base = await loadFont(data, count);
        const { rows, rise, height, pitch: step, display } = layout(c, text(value), w, size, inset, tracking, pitch, wrap, words, weight, style, base);
        c.beginPath();
        c.rect(0, 0, w, h);
        c.clip();
        c.fillStyle = c.strokeStyle = ink(color);
        if (spread < 0) c.filter = "blur(" + -spread + "px)";
        let y = top ? 0 : (h - rows.length * step) / 2;
        for (const row of rows) {
          const left = align === 1 ? (w - row.width) / 2 : align === 2 ? w - inset - row.width : inset;
          const baseline = y + rise + (step - height) / 2;
          c.direction = row.rtl ? "rtl" : "ltr";
          let cursor = left + (row.rtl ? row.width : 0);
          for (const piece of row.parts) {
            const origin = cursor;
            cursor += row.rtl ? -piece.width : piece.width;
            if (piece.end <= start || piece.start >= end) continue;
            c.font = piece.font;
            const before = display(prefix(piece.value, start - piece.start), piece.face);
            const through = display(prefix(piece.value, end - piece.start), piece.face);
            const part = through.slice(before.length);
            const x = row.rtl ? origin - c.measureText(through).width : origin + c.measureText(before).width;
            if (pass === 1) c.fillRect(x, y, c.measureText(part).width, step);
            else if (pass === 2 || pass === 3) c.fillRect(x, baseline + (pass === 2 ? 1 : -size / 3), c.measureText(part).width, 1);
            else if (spread > 0) {
              c.lineWidth = spread * 2;
              c.strokeText(part, x, baseline);
            } else c.fillText(part, x, baseline);
          }
          y += step;
        }
      } finally {
        c.restore();
      }
      if (color < 0) c.globalCompositeOperation = "source-in";
      return 0;
    },
  };
  return {
    addImage,
    async run(name: string, args: number[]) {
      if (closed || !Object.hasOwn(calls, name)) throw new Error("unsupported view operation " + name);
      return (await calls[name](...args)) ?? 0;
    },
    close() {
      closed = true;
      for (const url of urls) URL.revokeObjectURL(url);
      for (const { face } of fonts.values()) document.fonts.delete(face);
      urls.clear();
      fonts.length = 0;
      fallbacks.length = 0;
      drawings.clear();
      ramps.clear();
      images.clear();
      runs.clear();
      packed.clear();
    },
  };
}
