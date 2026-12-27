# Hilen packages

See [Databases](databases.md) for the SQLite and PostgreSQL libraries.

Hilen uses [the Hilen registry](https://libs.hilen.dev) by default.
The client verifies the signature on each public release index and checks
the files against its checksums. Set `HILEN_REGISTRY` to a local folder
or a trusted registry address to use another source. Only the default
registry uses the built-in public key.

Search with `hl search geo` and list versions with `hl info anna/geo`.
Use `hl add anna/geo` to install the latest available version.

See [templates and constraints](templates.md) for aliases, type groups and
specialized method blocks in a package interface.

## Use a package

Rebuild compiled libraries from source with the same compiler as the
application. Rebuild dependencies first. The binary interface is unstable.
When a registry archive has an incompatible ABI, the driver can rebuild it
from the verified sources included in that release.

Hilen reads source files beside `hilen.toml` and in subfolders under `src`.
All files share one package. Keep `export.hl` beside the manifest.
Folders with their own manifest belong to separate projects.

Use a file namespace to separate names within a package. A namespace can
span files. Imports can select names or introduce an alias. See
[configuration examples](../tests/integration/configuration.hl).

```hilen
import tools {
    build {
        compile
        cache { clear as clear_cache }
    }
    format { check }
}
```

Each nested block selects names from that namespace. The formatter combines
adjacent selections from the same package and preserves comments and aliases.

In `[targets]`, map each executable name to its entry file. Select one
with `--bin NAME`. All ordinary sources are shared. Unselected entry files
are excluded. In `[features]`, declare defaults. Use `--features a,b` to
replace the defaults or `--features -` to clear them. Conditional dependencies
can specify `feature`, `os` and `test`. Excluded dependencies are skipped
before resolution. See [target tests](../tests/integration/targets.hl).

The language server searches project symbols in the root folder and under `src`.
It matches letters in order, ignores case for English letters and returns up to
500 declarations. It includes fields and methods and skips function parameters.

The language server uses unsaved edits for files that exist on disk.
Errors are tracked across folders of the same package. A missing exported
name is marked in `export.hl`.
An open tab for a deleted file does not add it back to the package.
If the package fails to compile, Go to definition can still find names
in the files the server can parse.

Run `hl add geo 1.0.0` in the project folder. Use `hl update geo 1.1.0`
to select another exact version and `hl remove geo` to remove it.
Keep `hilen.toml` and `hilen.lock` with the project. Hilen resolves indirect
dependencies and rejects conflicting versions of the same name.
Only direct dependencies are visible to your code.

A versioned project or a project with registry dependencies needs explicit
standard library imports such as `import std { file json }`.
Unversioned projects without registry dependencies keep automatic imports
in files without an explicit standard library import.

Building a library writes one `.hllib` with ARM64, x86-64 and WebAssembly
objects. Use `lib = "libs/geo.hllib"` in the dependency entry to link a
local binary. The driver checks the package name and dependency signatures,
checks the library ABI before selecting a universal object, and links it with the app's runtime. Rebuild an incompatible archive with the current compiler. Native imports can
still need separate headers and libraries for the target.

The registry client prefers `universal.hllib`. It can also read older
target-specific builds. When no matching binary is listed, Hilen needs
the package source to build a local copy.
Projects share the cache under `$XDG_CACHE_HOME/hilen` or `.cache/hilen`
in your home directory. A cached project can build offline.
Templates specialize at compile time. Builds without external headers or
concurrency can reuse a separate object for package specializations.

## Windows, graphics and views

The [graphics toolchains](self-hosting.md#graphics-toolchains) supply
native libraries on Apple silicon and Linux x86-64. The
[browser runtime](browser.md#graphics-and-input) supplies window,
rendering and view services for WebAssembly objects. The
[graphics tests](roadmap/graphics.md#what-runs) use local binary-only
releases. Check the registry separately for public availability.

- [window](https://github.com/hilen/window) 0.3.0 provides windows, display sizes, pointer events and key presses and releases.
- [gpu](https://github.com/hilen/gpu) 0.3.0 renders to a window or an offscreen texture.
  The [triangle](https://github.com/hilen/gpu/tree/main/examples/triangle) uses both packages.
- [ui](https://github.com/hilen/ui) 0.2.0 provides views, layout, input, text, images and visual tests.
  The [counter](https://github.com/hilen/ui/tree/main/examples/counter) depends only on `ui`.
  See [running view tests](https://github.com/hilen/ui#run-the-tests) for previews and screenshots.

From the compiler repo, `make view-tests` builds the [registry test](../tests/registry/views)
with the installed `hl`. Run `tests/registry/views/target/views` to check layout,
taps and offscreen rendering. The first build downloads the pinned releases.

## Script libraries

Use the local packages under `libraries/` as path dependencies.
`web.Session` keeps cookies by origin and path. Its GET redirect handler
starts with fresh headers on another origin and refuses a downgrade to HTTP.
An HTTPS response lists every `Set-Cookie` line in `cookies`, and `headers`
keeps the first one.
Set `certificate_name` when connecting to an address by IP with a certificate
for a DNS name. Certificate and hostname checks stay enabled.

Set `log.Settings.syslog` to send entries through the system logger.
`crypto.legacy_triple_des_cbc` accepts whole blocks for legacy devices.

The mail, plist, pdf and html packages use the shared
`hilen-formats` program. Archive and diff run without that service.
Run `make install-formats` with Node, npm and Bun
installed. Keep the checkout in place and put `$HOME/.local/bin` on PATH.
`HILEN_FORMATS` selects another executable. The HTML renderer uses headless
Chromium with page scripts disabled. Use `html.render_pdf_with` and
`PdfOptions` to select screen styles or supply resources by URL. The renderer
blocks requests for resources that the caller did not supply. `HILEN_CHROMIUM`
selects a browser executable. Archive reads limit expanded data to 64 MiB.
The plist package handles XML. PDF edits support white rectangles and
UTF-16BE replacements in page content streams.

## Struct defaults and JSON

When you construct a struct, you can omit fields with defaults. Integers and
floats default to zero, booleans to `false`, text and collections to empty
values, and optional values to `None`. A struct itself has a default when all
its fields do. Use `=` for a different field default. An enum can mark one
case without fields with `[default]`. Use `[no_default]` on a type that
requires an explicit value.

When decoding JSON, a missing required field is an error. A missing optional
field becomes `None`. This also applies if the field has a struct initializer.

Enum labels use `snake_case`. Cases can declare named fields directly. When
each case with data has named fields or carries one ordinary struct, Hilen puts
the case label and its fields in one JSON object. The enum name gives the tag
key. Use `tag` to choose another key and `content` with a tag to put the data
under a separate key.

```hilen
Op {
    CreateList(id: Text name: Text)
    DeleteList(id: Text)
}
```

`CreateList` encodes as `{"op":"create_list","id":"list-1","name":"Home"}`.

## Application libraries

The [web client](../libraries/web) supports plain HTTP through `web.http`
and encrypted connections through `web.https`. Use `web.client_from_origin`
for an origin that includes its scheme and optional port. Pass query values
as the optional second argument to `get`. Use `send_bytes` for binary data and `post_form` for multipart
uploads. Check `web.is_timeout` when handling a failed request.
For HTTPS text replies, the client joins the body bytes before checking UTF-8.
A chunk can split a letter. Invalid text returns an error.
The response parser joins repeated `Vary` fields in their original order.
Clients and server requests use `web.Method` for HTTP verbs. Use
`get_json` to decode a response, `send_json` to encode a request and
decode its response, and `write_json` to allow an empty success body.
These helpers check the HTTP status before decoding a success response.
Use `Request.decode` to decode a JSON body on the server.

Use `uuid.new_v4` to generate a `db.Uuid`. Use `Uuid.parse` to validate and
normalize text into a UUID. The `v4` and `parse` functions in `uuid` return
text. Use `json_array_elements` from `std.json` to get the original JSON
text of each array element.

The [apns library](../libraries/apns) signs and caches provider tokens with
`jwt` and sends notifications using an HTTP/2-capable `curl`. Its `send`
method returns true when Apple rejects the device token as unusable.

Open a WebSocket with `client.websocket(path).await?`. On a shared listener,
pass a `web.WebSocketRoute` to `web.serve_routes`. Give the route a request
matcher, a socket handler and a connection limit. Open sockets use their
own slots, leaving the HTTP workers available. The first frame can arrive
with the upgrade request.
For servers that manage their own streams, use `web.accept_websocket(stream,
head)?` after reading the request headers.
`socket.poll(seconds)?` returns a `web.WsMessage`. Handle idle and closed
connections separately. The [WebSocket tests](../tests/sources/websocket/main.hl)
cover text, binary frames, fragmented characters and secure connections.

The [log library](../libraries/log) has separate console and file formats.
Use `daily` to rotate files at midnight in UTC and `background` to queue
writes. Check the result of `flush` or `shutdown` for delivery errors.
The compiler supplies the source filename and line to `write`.

See the [runtime guide](runtime.md) for shutdown, tasks, text and child processes.

## Serve a page

In the [web library](../libraries/web), return `web.html(status, body)` for
an HTML page or `web.text(status, body)` for plain text. Both use UTF-8.
Use `web.reply` for JSON.
Escape text before inserting it into HTML with `html.escape_text`.

Use `web.static("public", request.path)` to serve files from a dedicated
public folder. A trailing slash selects `index.html`. Missing files, hidden
path components and paths outside the folder return 404. The helper reads
the whole file into memory. For large files use `HttpStream.send_file`.

## Supported platforms

Set `platforms = ["linux"]` under `[package]` in `hilen.toml` to limit
a project to Linux. Use a list such as `["macos", "windows"]` for several
platforms. Omit the field to allow every target.

The compiler rejects an unsupported target before it resolves dependencies.
Use `hl supports <project folder>` to check the manifest against the host
platform. The command prints `true` or `false` without resolving dependencies.

## Publish a library

Run `hl login` and enter the code on the GitHub page in your browser.
Community package names start with your GitHub login at first sign-in.
That name stays fixed when your login changes. The registry tracks ownership
by account number. Only the official publisher can use `hl publish --official`.

Each upload allows 100 MB including
the index. The client splits large uploads across requests.
Use `hl withdraw anna/geo 1.0.0` to hide a release from new installations
and updates. Projects that already locked it can still download it.

Give the package a name and a version such as `1.0.0` in the `[package]`
section of `hilen.toml`. List public names in `export.hl`. Use exact versions
for dependencies. Run `hl publish geo` from the parent of the library folder.
The release includes the manifest, `universal.hllib`, the sources and a
signed index of SHA-256 checksums. The registry stores all sources in one
folder. Give each source file a unique name.

Use `hl publish --source-only folder` for a library that needs system
headers and libraries on the target machine. It needs headers in `native/` or a
nonempty `[native]` table, plus exact dependency versions. Put the required headers directly
in `native/`. Each header must be a regular file. The release includes the
Hilen files, headers and manifest. The registry signs their checksums.
The compiler verifies the package and builds its sources with the application.
For a nonempty `[native]` table the consumer needs the listed development
packages and `pkg-config`. This mode cannot be combined with a second native folder,
`portable-c` or `--binary-only`.

The interface in a `.hllib` file marks a parameter whose function goes to
another thread, like `&run`, and a function that gives a value with a `Weak`
in it, with a bare `&`. An `hl` older than these marks cannot read such a
library.

Use `hl publish --binary-only geo` to omit separate Hilen source files.
Public generic definitions can still contain source code. Inspect the
exported interface before publishing.

An optional second folder supplies native headers, sources and static
archives. This selects `macos-arm64.hllib` or `linux-x64.hllib` and cannot
be combined with `--binary-only`. Publish the other target with the same
manifest and Hilen sources. Each build has its own signed index. A
published build cannot be replaced. Existing locks retain their checksums.

## Prepare the official packages

Run `make package-libraries` to prepare portable C inputs and release
folders. The `portable-c` field names a file under `native`. The compiler
builds it with the Hilen code for each object target. Universal archives
can carry the interface headers needed by dependent libraries. Use
`make package-scripts` for the regular expression and XML inputs alone.

The [database targets](../Makefile), [secure package tests](../tests/sources/secure/packages.mk)
and [document tests](../tests/sources/documents/packages.mk) show the
dependency order and which manifests require versioned copies. Use a
fresh local `HILEN_REGISTRY` for verification. A binary-only upload takes
the project folder without a separate native folder. Source releases
also need their declared portable C file.

Check dependency versions and licenses before publishing. The
[distribution checklist](roadmap/portable-libraries.md#distribution)
covers signed indexes, old locks and release compatibility.
