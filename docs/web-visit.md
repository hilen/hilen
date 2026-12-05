# Visit record of a page

A page that freezes the browser or makes it die runs no more script, so it
cannot send anything at that moment. Sentry and the panic hook see nothing.
The visit record in `hilen/src/web_visit.rs` covers that case.

## Turning it on

An app returns a path on the origin of its page from `App::visit_report_path`,
like `Some("/api/visit")`. The default is `None`, and then nothing is kept or
sent. Native builds never read it. The app's backend takes a POST of JSON on
that path.

## What it keeps

1 record per visit, in local storage under the key `hilen_visit:<id>`. Every tab
of a site shares 1 local storage, so each visit writes a key of its own:

- `id`, `started` in Unix milliseconds, `url`, `agent`, `screen` as
  `<width>x<height> at <pixel ratio>`,
- `steps`, each with a `name` and `ms` since the start: `start`, `instance`
  before the adapter request, `adapter <backend> <name> <driver> <driver info>`,
  `device`, `surface`, `ui`, `first frame`, `error` and `panic`,
- `alive_ms` and `frames`, the time the page ran and the frames it presented,
- `hidden`, the tab was in the background at the last write,
- `closed`, `pagehide` came, the visit ended normally,
- `log`, the last 40 log lines, each cut to 300 characters.

The record goes to the server of the app, so it holds nothing a visitor
typed. `url` is the address with no query and no fragment. The lines of the
request code, `netrun`, stay out of `log`: each names the address of a
request, with a search word or a name in it. The rules are `visit_text.rs`.
The path of the page and the lines of the app itself are kept as they are,
an app that puts a name there has to say so in its privacy text.

A step is written at once, before the next call can hang. A heartbeat writes
the record every 5 seconds. A log line is only kept in memory and goes out with
the next step or heartbeat, a log line can come often.

## What it sends

The body is `{"kind": ..., "panic": ..., "error": ..., "visit": <the record>}`.

- `unfinished`: the next start of the page found a record with `closed` false
  that was not written for 3 minutes. A record written later belongs to a tab
  that is still open and stays. A browser can slow the timers of a tab in the
  background to 1 a minute, so the heartbeat of 5 seconds is no limit. The start
  sends such a record and deletes it, deletes every closed record, and reads the
  old key `hilen_visit` of the time when all tabs shared 1 record the same way.
  The rules are `visit_store.rs`. The last step and `alive_ms` say how far the
  visit got and how long it ran. With `hidden` true it may be a phone that
  killed a background tab, not a crash. A tab the browser stopped for over 3
  minutes and then woke is sent too, and writes its record again.
- `panic`: the panic hook sends it at once, with the panic text in `panic`, and
  marks the visit closed so the next start does not send it again.
- `error`: the window `error` event, a JS exception or a trap that no code caught.
  It goes through the Rust frames with no unwind, so it skips the panic hook and the
  drop of every value on its way. A borrow it held stays held and the page stops with
  no panic. The record logs `Uncaught JS error at <file>:<line>:<column>: <message>`,
  adds the step `error` and sends it at once, with that line in `error`. Only the
  first error of a visit goes out, a broken frame can throw on every frame. None goes
  out after a panic, whose trap comes to the same event.

Both go out as a sync request, the panic hook has to deliver before the
instance dies.

## Checking it

A page with the inspector, or any release page, shows `Visit record <id>
started` in the console at start. A visit that did not end shows `The visit
<id> did not end, it stopped after <step>` at the next start, and
`Sent the unfinished visit report`. Killing the tab from the task manager of
the browser leaves such a record, it goes out 3 minutes after its last write.

An error inside a handler of the event loop: run this in the console of the page.
The first call of `performance.now` after it throws, and that call comes from inside
the wasm code.

```js
const now = performance.now.bind(performance);
let armed = true;
performance.now = () => {
  if (armed) {
    armed = false;
    throw new Error("visit record test");
  }
  return now();
};
```

The page logs the error line, sends the `error` report and draws no more frames, a
scroll changes nothing. A reload then ends the page with no panic. With
`hilen-winit` 0.30.17 that reload panicked in `handle_unload` with `RefCell already
borrowed` at `runner.rs:683`, and the record held no trace of the error, see
[forks.md](forks.md).

## What it found first

On 2026-11-06 the first report showed a page on WebGL stopped after `device`.
On d-win, Edge 156 with ANGLE on Direct3D 11 hung in
`getProgramParameter(LINK_STATUS)` of the rect pipeline, the GPU process at a full
core. The fragment shader copied a whole instance out of the uniform array of
192 instances by a dynamic index. The link took 9 ms with 1 instance, 1.9 s with
64, 23 s with 128 and over a minute with 192. Reading the fields one by one
linked in 21 ms. So every UI shader on the uniform path takes a pointer to its
instance, `let instance = &instances[in.index];`, and a helper takes plain
fields, never the instance. The test
`no_shader_on_the_uniform_path_copies_its_instance` keeps it so.
