// Runs a Hilen program in a page. `make web-page` writes page.js from this file.

// Canvas exposes the final glyph, including automatic fallback. Read the supplied face for base coverage.
function fontMetadata(data            ) {
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const u16 = (at        ) => view.getUint16(at);
  const u32 = (at        ) => view.getUint32(at);
  const tables = new Map                ();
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
  function covers(code        ) {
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

const rgba = (r        , g        , b        , a        ) => `rgba(${r * 255},${g * 255},${b * 255},${a})`;
const ink = (color        ) => "#" + (color & 0xffffff).toString(16).padStart(6, "0");
const fitsBitmap = (w        , h        ) => w > 0 && h > 0 && w <= 32767 && h <= 32767 && w * h <= 67108864;

function bitmap(w        , h        ) {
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

  include(x        , y        ) {
    this.left = Math.min(this.left, x);
    this.top = Math.min(this.top, y);
    this.right = Math.max(this.right, x);
    this.bottom = Math.max(this.bottom, y);
  }
}

function finish(d         , style                        , width        , cap        , join        , even        ) {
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

function grainHash(input        ) {
  const state = (Math.imul(input, 747796405) + 2891336453) >>> 0;
  const word = Math.imul((state >>> ((state >>> 28) + 4)) ^ state, 277803737);
  return ((word >>> 22) ^ word) >>> 0;
}

function pathRamp(d         , stops             , kind        , x        , y        , u        , v        ,
    grain        , width        , cap        , join        , even        ) {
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
  const pattern = c.createPattern(tile.canvas, "no-repeat") ;
  pattern.setTransform(matrix.inverse().translate(left, top));
  finish(d, pattern, width, cap, join, even);
}

function encodeQoi(frame           ) {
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

function decodeQoi(bytes            ) {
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

export function pageUI(memory                    , text                             ) {
  let next = 1;
  let closed = false;
  const drawings = new Map                 ();
  const ramps = new Map              ();
  const images = new Map                                          ();
  const runs = new Map                  ();
  const packed = new Map                    ();
  const urls = new Set        ();
  const drawing = (id        ) => {
    const value = drawings.get(id);
    if (!value) throw new Error("invalid canvas");
    return value;
  };
  const ctx = (id        ) => drawing(id).ctx;
  const image = (id        ) => {
    const value = images.get(id);
    if (!value) throw new Error("invalid image");
    return value;
  };
  function bytes(address        , count        ) {
    if (address <= 0 || count < 0 || address + count > memory.buffer.byteLength) throw new RangeError("invalid image buffer");
    return new Uint8Array(memory.buffer, address, count);
  }
  function frame(id        ) {
    const c = ctx(id);
    return c.getImageData(0, 0, c.canvas.width, c.canvas.height);
  }
  function addImage(source        ) {
    if (closed || !fitsBitmap(source.width, source.height)) return 0;
    images.set(next, { source, refs: 1 });
    return next++;
  }
  function raw(data           ) {
    const c = bitmap(data.width, data.height);
    c.putImageData(data, 0, 0);
    return addImage(c.canvas);
  }
  async function decode(data                         ) {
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
  function translated(id        , x        , y        ) {
    const d = drawing(id);
    d.ctx.save();
    d.depth++;
    d.ctx.translate(x, y);
  }
  function endGroup(id        ) {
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
  function sample(id        , x        , y        , alpha         ) {
    const c = ctx(id);
    if (x < 0 || y < 0 || x >= c.canvas.width || y >= c.canvas.height) return -1;
    const [r, g, b, a] = c.getImageData(x, y, 1, 1).data;
    const channel = (v        ) => Math.round(v * a / 255);
    return alpha ? a : (channel(r) << 16) | (channel(g) << 8) | channel(b);
  }
  function blur(id        , radius        , outside           ) {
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
  function orient(c       , w        , h        , fx        , fy        , nearest        ) {
    c.save();
    c.translate(fx ? w : 0, fy ? h : 0);
    c.scale(fx ? -1 : 1, fy ? -1 : 1);
    c.imageSmoothingEnabled = !nearest;
  }
  let measuring                   ;
  const fonts                = [];
  const fallbacks                = [];
  let system = false, emoji = false;
  const encoder = new TextEncoder();
  const byteLength = (value        ) => encoder.encode(value).length;
  const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });
  async function loadFont(address        , count        ) {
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
  function browserGlyph(value        , family        ) {
    const probe = bitmap(64, 64);
    probe.font = "36px " + family;
    const draw = (ch        ) => {
      probe.clearRect(0, 0, 64, 64);
      probe.fillText(ch, 2, 44);
      return probe.getImageData(0, 0, 64, 64).data;
    };
    const missing = draw("\u{10ffff}");
    return draw(value).some((v, i) => v !== missing[i]);
  }
  function layout(c       , value        , width        , size        , inset        , tracking        ,
      pitch        , wrap        , words        , weight        , style          , base              ) {
    const families = fallbacks.map((entry) => entry.face.family);
    if (emoji) families.push("emoji");
    if (system) families.push("system-ui");
    const css = (face                         , bold        ) => {
      const first = face ? face.face.family : style.grid ? "monospace" : "system-ui";
      const numeric = bold > 1 ? bold : 400 + bold * 300;
      return Math.max(1, Math.min(1000, numeric)) + " " + size + "px " + [...new Set([first, ...families])].join(", ");
    };
    const display = (part        , face              ) => {
      if (!face || system) return part;
      return Array.from(part, (ch) => {
        const code = ch.codePointAt(0) ;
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
    function pieces(line        , offset        ) {
      const end = offset + byteLength(line);
      const points = [offset, end];
      for (const span of style.spans) {
        if (span.start > offset && span.start < end) points.push(span.start);
        if (span.end > offset && span.end < end) points.push(span.end);
      }
      points.sort((a, b) => a - b);
      const result                                                                                                   = [];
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
    const measure = (line        , offset        ) => pieces(line, offset).reduce((sum, part) => sum + part.width, 0);
    const rows                                                                                                  = [];
    let offset = 0;
    const push = (part        ) => {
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
    function advance(row                     , byte        ) {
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
  function prefix(value        , end        ) {
    const data = encoder.encode(value);
    let at = Math.max(0, Math.min(end, data.length));
    while (at > 0 && (data[at] & 192) === 128) at--;
    return new TextDecoder().decode(data.subarray(0, at));
  }
  const calls                              = {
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
        const code = new TextDecoder().decode(data.subarray(byte, byte + 4)).codePointAt(0) ;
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
      runs.get(id) .spans.push({ start, end, weight, font });
      return 0;
    },
    runs_room() { throw new Error("inline text objects are unavailable in a browser"); },
    runs_glyph() { throw new Error("explicit glyph indices are unavailable in a browser"); },
    async text_metric(value, data, count, w, size, inset, tracking, pitch, wrap, words, weight, metric, key, byte) {
      const c = measuring ??= bitmap(1, 1);
      const style = runs.get(key) ;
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
      const style = runs.get(key) ;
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
    async run(name        , args          ) {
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

export function browserAccess(memory                    ) {
  const files = new Map              ();
  const encoder = new TextEncoder();
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let cancel                          ;

  function add(file      ) {
    const name = file.name.replace(/[\\/\0]/g, "_");
    const path = "/selected/" + crypto.randomUUID() + "/" + name;
    if (encoder.encode(path).length >= 4096) throw new Error("file name too long");
    files.set(path, file);
    return path;
  }

  function string(address        , capacity        , value        ) {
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
    return new Promise      ((resolve, reject) => {
      const finish = (file       , reason = "file selection cancelled") => {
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

  async function pick(out        , size        , error        , capacity        ) {
    try {
      const file = await choose();
      string(out, size, add(file));
      return 1;
    } catch (reason) {
      string(error, capacity, reason instanceof Error ? reason.message : "cannot choose file");
      return 0;
    }
  }

  async function copy(address        , count        , image        , error        , capacity        ) {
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

  async function read(operation        , [address, length, offset, out, count]          ) {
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

  return { add, string, pick, copy, read, file(path        ) { return files.get(path); }, release(path        ) { files.delete(path); }, close() {
    cancel?.();
    files.clear();
  } };
}

async function movieTiming(file      ) {
  // Read the MP4 sample times without loading the encoded video into memory.
  let position = 0;
  let movie                      ;
  while (position + 8 <= file.size) {
    const header = new DataView(await file.slice(position, position + 16).arrayBuffer());
    let size = header.getUint32(0) || file.size - position;
    const prefix = size === 1 ? 16 : 8;
    if (size === 1) size = Number(header.getBigUint64(8));
    if (size < prefix || size > file.size - position) return;
    if (header.getUint32(4) === 0x6d6f6f76) {
      if (size > 32 * 1024 * 1024) return;
      movie = new DataView(await file.slice(position + prefix, position + size).arrayBuffer());
      break;
    }
    position += size;
  }
  if (!movie) return;
  const data = movie;

  function children(box     , name        ) {
    const found        = [];
    for (let at = box.from; at + 8 <= box.end;) {
      const size = data.getUint32(at);
      if (size < 8 || at + size > box.end) throw new Error("invalid movie box");
      const type = String.fromCharCode(...new Uint8Array(data.buffer, at + 4, 4));
      if (type === name) found.push({ from: at + 8, end: at + size });
      at += size;
    }
    return found;
  }
  let video                 ;
  let audio = false;
  for (const track of children({ from: 0, end: data.byteLength }, "trak")) {
    const mdia = children(track, "mdia")[0];
    const handler = children(mdia, "hdlr")[0];
    const type = data.getUint32(handler.from + 8);
    if (type === 0x76696465 && !video) video = mdia;
    if (type === 0x736f756e) audio = true;
  }
  if (!video) return;
  const header = children(video, "mdhd")[0];
  const scale = data.getUint32(header.from + (data.getUint8(header.from) === 1 ? 20 : 12));
  const table = children(children(video, "minf")[0], "stbl")[0];
  const timing = children(table, "stts")[0];
  const entries = data.getUint32(timing.from + 4);
  if (!scale || entries > (timing.end - timing.from - 8) / 8) return;
  const times                = [];
  let count = 0, duration = 0;
  for (let i = 0; i < entries; i++) {
    const at = timing.from + 8 + i * 8;
    const n = data.getUint32(at), step = data.getUint32(at + 4) / scale;
    if (!n || !step) return;
    times.push({ first: count, count: n, start: duration, step });
    count += n;
    duration += n * step;
  }
  if (count && duration) return { times, count, duration, audio };
}

async function mediaWait   (promise            , signal             ) {
  let timer                               ;
  let abort            ;
  const cancelled = new Promise       ((_, reject) => {
    abort = () => reject(new Error("media closed"));
    if (signal.aborted) abort();
    signal.addEventListener("abort", abort, { once: true });
    timer = setTimeout(() => reject(new Error("media request timed out")), 15000);
  });
  try {
    return await Promise.race([promise, cancelled]);
  } finally {
    clearTimeout(timer );
    signal.removeEventListener("abort", abort );
  }
}

async function videoReady(video                  , event        , start            , signal             ) {
  const handlers = new AbortController();
  const options = { signal: handlers.signal };
  try {
    await mediaWait(new Promise      ((resolve, reject) => {
      video.addEventListener(event, () => resolve(), options);
      video.addEventListener("error", () => reject(new Error("video decode failed")), options);
      start();
    }), signal);
  } finally {
    handlers.abort();
  }
}

function releaseVideo(video                  ) {
  video.pause();
  if (video.src.startsWith("blob:")) URL.revokeObjectURL(video.src);
  video.srcObject = null;
  video.removeAttribute("src");
  video.load();
}

export function browserMedia(file                                    , addImage                                     ,
    text                             , write                                                              ) {
  const clips = new Map              ();
  const sounds = new Map               ();
  const cameras = new Map                 ();
  let next = 1;
  let lifetime = new AbortController();
  function snapshot(video                  , w        , h        ) {
    if (w <= 0 || h <= 0 || w > 16384 || h > 16384 || w * h > 67108864) return 0;
    const canvas = new OffscreenCanvas(w, h);
    const c = canvas.getContext("2d");
    if (!c) return 0;
    c.drawImage(video, 0, 0, w, h);
    return addImage(canvas);
  }
  async function open(path        , track        ) {
    const source = file(path);
    if (!source || track < -1 || track > 0) return 0;
    const signal = lifetime.signal;
    const video = document.createElement("video");
    video.playsInline = true;
    video.muted = true;
    video.preload = "auto";
    try {
      const timing = await movieTiming(source);
      if (!timing || (track === 0 && !timing.audio) || signal.aborted) return 0;
      const url = URL.createObjectURL(source);
      await videoReady(video, "loadeddata", () => { video.src = url; }, signal);
      let audio                         ;
      if (timing.audio) {
        if (source.size > 256 * 1024 * 1024 || timing.duration * 48000 * 8 > 128 * 1024 * 1024) throw new Error("audio exceeds decode budget");
        const decoder = new OfflineAudioContext(2, 1, 48000);
        audio = await mediaWait(decoder.decodeAudioData(await source.arrayBuffer()), signal);
      }
      if (signal.aborted || !video.videoWidth || !video.videoHeight) throw new Error("video unavailable");
      clips.set(next, { ...timing, video, audio, refs: 1, pending: Promise.resolve() });
      return next++;
    } catch {
      releaseVideo(video);
      return 0;
    }
  }
  async function frame(id        , index        , w        , h        ) {
    const clip = clips.get(id);
    if (!clip || index < 0 || index >= clip.count || !Number.isSafeInteger(index)) return 0;
    const signal = lifetime.signal;
    const result = clip.pending.then(async () => {
      if (signal.aborted || !clips.has(id)) return 0;
      const entry = clip.times.find((part) => index < part.first + part.count) ;
      const at = entry.start + (index - entry.first + 0.5) * entry.step;
      if (clip.video.currentTime !== at) {
        await videoReady(clip.video, "seeked", () => { clip.video.currentTime = at; }, signal);
      }
      return clips.has(id) ? snapshot(clip.video, w, h) : 0;
    });
    clip.pending = result.then(() => {}, () => {});
    return result.catch(() => 0);
  }
  function stopSound(id        ) {
    const sound = sounds.get(id);
    if (!sound) return;
    sounds.delete(id);
    sound.gain.disconnect();
    return sound.context.close().then(() => 0, () => 0);
  }
  function stopCamera(id        ) {
    const camera = cameras.get(id);
    if (!camera) return;
    cameras.delete(id);
    camera.cancel.abort();
    for (const track of camera.stream.getTracks()) track.stop();
    releaseVideo(camera.video);
  }
  async function cameraOpen(address        , capacity        ) {
    const signal = lifetime.signal;
    let expired = false;
    let id = 0;
    try {
      if (!navigator.mediaDevices?.getUserMedia) throw new Error("camera unavailable");
      const request = navigator.mediaDevices.getUserMedia({ video: true, audio: false });
      request.then((stream) => {
        if (expired || signal.aborted) for (const track of stream.getTracks()) track.stop();
      }, () => {});
      const stream = await mediaWait(request, signal);
      const video = document.createElement("video");
      const cancel = new AbortController();
      id = next++;
      cameras.set(id, { stream, video, cancel });
      for (const track of stream.getTracks()) track.addEventListener("ended", () => stopCamera(id), { signal: cancel.signal });
      video.muted = true;
      video.playsInline = true;
      video.srcObject = stream;
      await mediaWait(video.play(), cancel.signal);
      if (signal.aborted || !cameras.has(id)) throw new Error("camera disconnected");
      return id;
    } catch (reason) {
      expired = true;
      stopCamera(id);
      const message = reason instanceof DOMException && reason.name === "NotAllowedError" ? "camera permission denied"
        : reason instanceof Error ? reason.message : "cannot open camera";
      write(address, capacity, message.slice(0, 60));
      return 0;
    }
  }
  async function cameraNext(id        , address        , capacity        ) {
    const camera = cameras.get(id);
    if (camera) {
      const { video, cancel, stream } = camera;
      let callback = 0;
      try {
        await mediaWait(new Promise      ((resolve) => {
          callback = video.requestVideoFrameCallback(() => resolve());
        }), cancel.signal);
        if (stream.active && cameras.has(id)) return snapshot(video, video.videoWidth, video.videoHeight);
      } catch {
        stopCamera(id);
      } finally {
        video.cancelVideoFrameCallback(callback);
      }
    }
    write(address, capacity, "camera disconnected");
    return 0;
  }
  const commands                                       = [];
  let taken = 0;
  let session                                                                                     ;
  const actions                                 = [
    ["play", 1], ["pause", 2], ["stop", 4], ["nexttrack", 5], ["previoustrack", 6], ["seekto", 7],
  ];
  function clearSession() {
    commands.length = 0;
    taken = 0;
    if (!session) return;
    session = undefined;
    if (!navigator.mediaSession) return;
    for (const [action] of actions) {
      try { navigator.mediaSession.setActionHandler(action, null); } catch {}
    }
    navigator.mediaSession.metadata = null;
    navigator.mediaSession.playbackState = "none";
    navigator.mediaSession.setPositionState?.();
  }
  const calls                                                                         = {
    video_open(path, track) { return open(text(path), track); },
    video_retain(id) {
      const clip = clips.get(id);
      if (clip) clip.refs++;
    },
    video_drop(id) {
      const clip = clips.get(id);
      if (clip && --clip.refs === 0) {
        clips.delete(id);
        releaseVideo(clip.video);
      }
    },
    video_info(id, field) {
      const clip = clips.get(id);
      if (!clip) return 0;
      const { video, count, duration, audio } = clip;
      return [video.videoWidth, video.videoHeight, count / duration, duration, count, audio?.length ?? 0][field] ?? 0;
    },
    video_frame: frame,
    playback_new(volume) {
      if (!Number.isFinite(volume) || volume < 0 || !globalThis.AudioContext) return 0;
      try {
        const context = new AudioContext({ sampleRate: 48000 });
        const gain = context.createGain();
        gain.gain.value = volume;
        gain.connect(context.destination);
        sounds.set(next, { context, gain, parts: [], duration: 0 });
        return next++;
      } catch {
        return 0;
      }
    },
    playback_append(id, key, start, end) {
      const clip = clips.get(key), sound = sounds.get(id);
      if (!clip || !sound || sound.began !== undefined || !(start >= 0 && end > start && end <= 86400)) return 0;
      sound.parts.push({ audio: clip.audio, start, duration: end - start });
      sound.duration += end - start;
      return 1;
    },
    async playback_start(id) {
      const sound = sounds.get(id);
      if (!sound || sound.began !== undefined || !sound.parts.length) return 0;
      const { context, gain } = sound;
      try {
        if (context.state !== "running" && !navigator.userActivation.hasBeenActive) return 0;
        await mediaWait(context.resume(), lifetime.signal);
        if (!sounds.has(id)) return 0;
        sound.began = context.currentTime;
        let at = sound.began;
        for (const { audio, start, duration } of sound.parts) {
          if (audio && start < audio.duration) {
            const node = context.createBufferSource();
            node.buffer = audio;
            node.connect(gain);
            node.start(at, start, Math.min(duration, audio.duration - start));
          }
          at += duration;
        }
        return 1;
      } catch {
        await stopSound(id);
        return 0;
      }
    },
    playback_time(id) {
      const sound = sounds.get(id);
      if (!sound) return -1;
      return sound.began === undefined ? 0 : Math.min(sound.duration, sound.context.currentTime - sound.began);
    },
    playback_drop: stopSound,
    camera_open: cameraOpen,
    camera_next: cameraNext,
    camera_drop: stopCamera,
    media_set(title, artist, album, duration) {
      clearSession();
      session = { title: text(title), duration, playing: false, position: 0 };
      if (!navigator.mediaSession) return;
      navigator.mediaSession.metadata = new MediaMetadata({ title: session.title, artist: text(artist), album: text(album) });
      for (const [action, kind] of actions) {
        try {
          navigator.mediaSession.setActionHandler(action, (event) => {
            commands.push({ kind, position: event.seekTime ?? 0 });
          });
        } catch {}
      }
    },
    media_playback(playing, position) {
      if (!session) return;
      session.playing = !!playing;
      session.position = position;
      if (!navigator.mediaSession) return;
      navigator.mediaSession.playbackState = playing ? "playing" : "paused";
      if (session.duration > 0 && Number.isFinite(session.duration) && Number.isFinite(position)) {
        navigator.mediaSession.setPositionState?.({ duration: session.duration, position: Math.max(0, Math.min(position, session.duration)) });
      }
    },
    media_command(kind, position) { if (session) commands.push({ kind, position }); },
    media_next() {
      const item = commands.shift();
      taken = item?.position ?? 0;
      return item?.kind ?? 0;
    },
    media_take() { return taken; },
    media_matches(title, duration, position, playing) {
      return Number(!!session && session.title === text(title) && session.duration === duration &&
        session.position === position && session.playing === !!playing);
    },
    media_clear: clearSession,
    media_empty() { return Number(!session); },
  };
  return {
    handles(name        ) { return Object.hasOwn(calls, name); },
    async run(name        , args          ) { return (await calls[name](...args)) ?? 0; },
    close() {
      lifetime.abort();
      lifetime = new AbortController();
      for (const id of cameras.keys()) stopCamera(id);
      for (const id of sounds.keys()) stopSound(id);
      for (const clip of clips.values()) releaseVideo(clip.video);
      clips.clear();
      clearSession();
    },
  };
}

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

function pageImports(post                            , service                        , imports                                      ) {
  const reply = new SharedArrayBuffer(16);
  const status = new Int32Array(reply, 0, 1);
  const result = new Float64Array(reply, 8);
  const call = (operation        ) => {
    if (operation.startsWith("screen_") && typeof Atomics.waitAsync === "function") {
      return new WebAssembly.Suspending(async (...args          ) => {
        const reply = new SharedArrayBuffer(16);
        const status = new Int32Array(reply, 0, 1);
        post({ service, operation, args, reply });
        await Atomics.waitAsync(status, 0, 0).value;
        if (Atomics.load(status, 0) !== 1) throw new Error(`${service} ${operation} failed`);
        return new Float64Array(reply, 8)[0];
      });
    }
    return (...args          ) => {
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

function watchCanvas(canvas                   , keyboard                                , clipboard         , textEvent                        ) {
  const listeners = new AbortController();
  const options = { signal: listeners.signal };
  const queues = new Set             ();
  const send = (event           ) => {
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
  let pending                       ;
  const commit = (value        ) => {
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
    const input = event              ;
    if (composing || input.isComposing) return;
    if (input.inputType === "insertFromComposition") editor.value = "";
    else commit(editor.value);
  }, options);
  const key = (event               ) => {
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
    for (const action of ["copy", "cut"]         ) {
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
  const pointer = (event              ) => {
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
  return { queues, cancel, position(x        , y        , width        , height        , cursor        ) {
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

function attachCanvas(title        , visible         , clipboard         ) {
  const canvas = document.createElement("canvas");
  canvas.tabIndex = 0;
  canvas.setAttribute("aria-label", title);
  canvas.style.cssText = "position:fixed;inset:0;width:100%;height:100%;touch-action:none";
  canvas.hidden = !visible;
  document.body.append(canvas);
  const events          = [];
  let input                                            ;
  let textInput = false;
  let textArea                                                                    ;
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
  const contacts = new Map                  ();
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

  let pressed                                                  ;
  const controls = new Set        ();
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
  const interrupted = (event              ) => {
    if (pressed?.id === event.pointerId) cancel();
  };
  canvas.addEventListener("pointercancel", interrupted, options);
  canvas.addEventListener("lostpointercapture", interrupted, options);
  const touch = (event              ) => {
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
  for (const event of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"]         ) {
    canvas.addEventListener(event, touch, options);
  }
  const keyboard = (event               ) => {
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
    canvas, events, sizes, measure, refs: 1, key: "", released: false, point: [0, 0], current: undefined                     ,
    textInput(enabled         ) {
      textInput = enabled;
      if (enabled) editor();
      else closeEditor();
      return 1;
    },
    textArea(x        , y        , width        , height        , cursor        ) {
      if (width < 0 || height < 0) return 0;
      textArea = [x, y, width, height, cursor];
      input?.position(...textArea);
      return 1;
    },
    safeInset(edge        ) {
      return Math.round(parseFloat(getComputedStyle(canvas).getPropertyValue(`--safe-${edges[edge]}`))) || 0;
    },
    watch(queue             ) {
      editor().queues.add(queue);
    },
    unwatch(queue             ) {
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

function readString(memory                    , address        ) {
  const bytes = new Uint8Array(memory.buffer);
  if (address <= 0 || address >= bytes.length) throw new RangeError("invalid string");
  const end = bytes.indexOf(0, address);
  if (end < 0) throw new RangeError("unterminated string");
  return new TextDecoder().decode(bytes.slice(address, end));
}

function pageWindows(memory                    , clipboard         , access                                  , releaseMedia            ) {
  const streams = new Map                                                    ();
  let stream = 0;
  let active                                             ;
  let handle = 0;
  const close = () => {
    releaseMedia();
    access.close();
    streams.clear();
    active?.close();
    active = undefined;
  };
  const run = ({ operation, args, service }             ) => {
    const [id, a, b, visible] = args;
    if (service === "file") return access.read(operation, args);
    if (operation === "screen_active") {
      if (!id) active?.deactivate();
      return 0;
    }
    if (operation === "events_new") {
      if (!active || id !== handle) return 0;
      const queue              = [];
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
  return { close, run, retain(id        ) {
    if (!active || id !== handle) throw new Error("invalid window handle");
    const target = active;
    target.refs++;
    return { canvas: target.canvas, measure: target.measure, drop() {
      if (--target.refs === 0 && active === target) close();
    } };
  } };
}

function pageGPU(memory                    , windows                                ) {
  const devices = new Map                     ();
  const surfaces = new Map                 ();
  const pipelines = new Map                                                             ();
  let next = 1;
  let closed = false;
  const format = "bgra8unorm";
  const usage = () => GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC | GPUTextureUsage.COPY_DST;
  const check = (owner             ) => {
    if (closed) throw new Error("page closed");
    if (owner.failure) throw new Error(owner.failure);
  };
  const release = (owner             ) => {
    if (--owner.refs === 0) owner.device.destroy();
  };
  const dropSurface = (surface         ) => {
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
  async function checked   (owner             , work         , discard                                  )             {
    check(owner);
    const { device } = owner;
    device.pushErrorScope("out-of-memory");
    device.pushErrorScope("validation");
    let result               ;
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
  async function frame(surface         , operation        , a        , b        , width        , height        ) {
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
        pass.setPipeline(program .pipeline);
        pass.draw(b);
        pass.end();
        device.queue.submit([encoder.finish()]);
      }
    });
    await device.queue.onSubmittedWorkDone();
    check(owner);
    return 1;
  }
  async function perform({ operation, args: [, id, a, b, width, height] }             ) {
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
  function run(request             ) {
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
  let lock                              ;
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
  function run(operation        , value = 0) {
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

function pageGraphics(memory                    , module                    ) {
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
  }, async receive(request             ) {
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

export async function runThread(start       , post                            ) {
  const { module, memory, counters, processors, thread } = start;
  let exports                       = {};
  const exit = (code        ) => post({ order: Atomics.add(counters, ORDER, 1), exit: code });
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

  const limit = 64 * 1024;
  let pending           = [];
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
        await fetch(path, { method: "POST", body: body             }).catch(() => {});
      }
    }
    sending = false;
  }

  return (path        , body             ) => {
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
  const graphics = pageGraphics(shared.memory, module);
  let stopped = false;
  const stop = () => {
    stopped = true;
    window.removeEventListener("pagehide", hide);
    for (const worker of workers) worker.terminate();
    graphics.close();
  };
  const hide = (event                     ) => {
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
  const startWorker = (start       ) => {
    const worker = new Worker(import.meta.url, { type: "module" });
    workers.push(worker);
    worker.onerror = () => {
      if (stopped) return;
      stop();
      if (program.report) report("exit/1");
    };
    worker.onmessage = ({ data }                       ) => {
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
  onmessage = ({ data }                     ) => runThread(data, (message) => postMessage(message));
}
