type Clip = {
  video: HTMLVideoElement;
  audio?: AudioBuffer;
  times: { first: number; count: number; start: number; step: number }[];
  duration: number;
  count: number;
  refs: number;
  pending: Promise<void>;
};
type Sound = {
  context: AudioContext;
  gain: GainNode;
  parts: { audio?: AudioBuffer; start: number; duration: number }[];
  began?: number;
  duration: number;
};
type Capture = { video: HTMLVideoElement; stream: MediaStream; cancel: AbortController };

async function movieTiming(file: File) {
  // Read the MP4 sample times without loading the encoded video into memory.
  let position = 0;
  let movie: DataView | undefined;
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
  type Box = { from: number; end: number };
  function children(box: Box, name: string) {
    const found: Box[] = [];
    for (let at = box.from; at + 8 <= box.end;) {
      const size = data.getUint32(at);
      if (size < 8 || at + size > box.end) throw new Error("invalid movie box");
      const type = String.fromCharCode(...new Uint8Array(data.buffer, at + 4, 4));
      if (type === name) found.push({ from: at + 8, end: at + size });
      at += size;
    }
    return found;
  }
  let video: Box | undefined;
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
  const times: Clip["times"] = [];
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

async function mediaWait<T>(promise: Promise<T>, signal: AbortSignal) {
  let timer: ReturnType<typeof setTimeout>;
  let abort: () => void;
  const cancelled = new Promise<never>((_, reject) => {
    abort = () => reject(new Error("media closed"));
    if (signal.aborted) abort();
    signal.addEventListener("abort", abort, { once: true });
    timer = setTimeout(() => reject(new Error("media request timed out")), 15000);
  });
  try {
    return await Promise.race([promise, cancelled]);
  } finally {
    clearTimeout(timer!);
    signal.removeEventListener("abort", abort!);
  }
}

async function videoReady(video: HTMLVideoElement, event: string, start: () => void, signal: AbortSignal) {
  const handlers = new AbortController();
  const options = { signal: handlers.signal };
  try {
    await mediaWait(new Promise<void>((resolve, reject) => {
      video.addEventListener(event, () => resolve(), options);
      video.addEventListener("error", () => reject(new Error("video decode failed")), options);
      start();
    }), signal);
  } finally {
    handlers.abort();
  }
}

function releaseVideo(video: HTMLVideoElement) {
  video.pause();
  if (video.src.startsWith("blob:")) URL.revokeObjectURL(video.src);
  video.srcObject = null;
  video.removeAttribute("src");
  video.load();
}

export function browserMedia(file: (path: string) => File | undefined, addImage: (canvas: OffscreenCanvas) => number,
    text: (address: number) => string, write: (address: number, capacity: number, message: string) => void) {
  const clips = new Map<number, Clip>();
  const sounds = new Map<number, Sound>();
  const cameras = new Map<number, Capture>();
  let next = 1;
  let lifetime = new AbortController();
  function snapshot(video: HTMLVideoElement, w: number, h: number) {
    if (w <= 0 || h <= 0 || w > 16384 || h > 16384 || w * h > 67108864) return 0;
    const canvas = new OffscreenCanvas(w, h);
    const c = canvas.getContext("2d");
    if (!c) return 0;
    c.drawImage(video, 0, 0, w, h);
    return addImage(canvas);
  }
  async function open(path: string, track: number) {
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
      let audio: AudioBuffer | undefined;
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
  async function frame(id: number, index: number, w: number, h: number) {
    const clip = clips.get(id);
    if (!clip || index < 0 || index >= clip.count || !Number.isSafeInteger(index)) return 0;
    const signal = lifetime.signal;
    const result = clip.pending.then(async () => {
      if (signal.aborted || !clips.has(id)) return 0;
      const entry = clip.times.find((part) => index < part.first + part.count)!;
      const at = entry.start + (index - entry.first + 0.5) * entry.step;
      if (clip.video.currentTime !== at) {
        await videoReady(clip.video, "seeked", () => { clip.video.currentTime = at; }, signal);
      }
      return clips.has(id) ? snapshot(clip.video, w, h) : 0;
    });
    clip.pending = result.then(() => {}, () => {});
    return result.catch(() => 0);
  }
  function stopSound(id: number) {
    const sound = sounds.get(id);
    if (!sound) return;
    sounds.delete(id);
    sound.gain.disconnect();
    return sound.context.close().then(() => 0, () => 0);
  }
  function stopCamera(id: number) {
    const camera = cameras.get(id);
    if (!camera) return;
    cameras.delete(id);
    camera.cancel.abort();
    for (const track of camera.stream.getTracks()) track.stop();
    releaseVideo(camera.video);
  }
  async function cameraOpen(address: number, capacity: number) {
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
  async function cameraNext(id: number, address: number, capacity: number) {
    const camera = cameras.get(id);
    if (camera) {
      const { video, cancel, stream } = camera;
      let callback = 0;
      try {
        await mediaWait(new Promise<void>((resolve) => {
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
  const commands: { kind: number; position: number }[] = [];
  let taken = 0;
  let session: { title: string; duration: number; playing: boolean; position: number } | undefined;
  const actions: [MediaSessionAction, number][] = [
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
  const calls: Record<string, (...args: number[]) => number | void | Promise<number>> = {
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
    handles(name: string) { return Object.hasOwn(calls, name); },
    async run(name: string, args: number[]) { return (await calls[name](...args)) ?? 0; },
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
