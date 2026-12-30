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

## Start a project

Follow the [notes app guide](guide.md) to build on the workspace that
`hl new <name> --app` creates.

Use `hl new <name>` to create a folder with a manifest, a program that
prints a greeting and one test. The name follows the package naming
rules. Start with a lowercase ASCII letter and use lowercase letters,
digits or underscores. The command refuses reserved names and existing
paths. Run `hl run <name>` and `hl test <name>` from the parent folder.

Use `hl new <name> --app` for a [workspace](#workspaces) with three
members. The `api` library exports `GET /api/messages/:id` with a typed
path and response. The `server` applies an embedded SQL migration to SQLite,
registers a path-only handler with `PublicRouter.on_empty` and starts it with
`web.serve_router`. The `app` opens a window with a button that loads the
first message by passing its path to `client.call`.

Run `hl build <name>` to build all three members. Start the server with
`hl run <name>/server` and open the window with `hl run <name>/app`.
The server listens on `127.0.0.1:8080` and uses `messages.db` in its
working directory. Both programs read `PORT` with `from_env`. Set `PORT`
for both programs to change the port. Set `DATABASE_PATH` for the server
to change the database path. The root
manifest supplies the example bundle ID and version.

The registry needs `web` 1.4.5, `db` 1.2.0, `sqlite` 1.1.2 and
`ui` 0.2.2. The SQLite release must use `db` 1.2.0 and the UI release
must include `gm` 0.2.2 as a dependency. Run `hl test tests/new_app` from
the Hilen checkout with `HILEN_TEST_COMPILER` set to the driver under test
and a registry containing those releases. The test builds all three members
and checks that the server reads the seed message and returns 404 for a
missing one.

## Use a package

Run `hl build .` in the package folder, or pass its path to `hl build`.
Put flags before the path, as in `hl build --release app`.
Run a program package with `hl run app`.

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
Hover and Go to definition also resolve named functions used as callbacks.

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
Adding, changing or deleting a regular file read by
[`embed_folder`](runtime.md#files-and-volumes) invalidates the cached build.
Templates specialize at compile time. Builds without external headers or
concurrency can reuse a separate object for package specializations.

## Workspaces

Put a `hilen.toml` in the workspace root and list each package folder in
`[workspace].members`. A member has its own `hilen.toml` with a
`[package]` table. Use paths relative to the workspace root in `members`.

```toml
[workspace]
members = ["app", "api"]

[dependencies]
geo = "1.0.0"
ui = { path = "../ui" }
```

Declare each library source in the root. Paths in the root dependency
table are relative to the root. Each member lists the libraries it uses
by name under `[dependencies]`. Use `{ workspace = true }` to add conditions
to an inherited dependency.
A member can point directly at another listed member with `path` and can
put dependency conditions such as `test` or `os` on its own entries.

```toml
[package]
name = "app"
display-name = "Example"

[dependencies]
geo
ui
api = { path = "../api" }
```

From the root, `hl build .` builds every member and `hl test .` runs their tests.
In a member folder the same commands work on that member. Build artifacts
stay with the member. Keep one `hilen.lock` at the root. It holds registry
pins used by the members. Run dependency commands that change a shared
version from the root.

For an app workspace, put its Apple identity and release settings in the
root manifest. The workspace shares the root `[apple]` table and the
orientation in `[mobile]` across members. The macOS and App Store icon
paths are relative to the root.

```toml
[apple]
bundle-id = "org.example.app"
macos-version = "1.2.3"

[mobile]
orientation = "portrait"

[app-store]
project = "app"
team = "ABCDE12345"
version = "4.5.6"
build = "7"
icon = "assets/ios-icon.png"
```

The example gives the macOS and iPhone bundles different versions and the
same bundle id and build number. `hl fly` uses `app-store.project` to
choose the member to archive or upload. Member code can read `bundle_id`,
`team_id`, `build_number` and the target's `version` from `build_info`
in `std.system`.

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

## Enums with named fields

A case can give names to the values it holds. Supply every field as
`name: value` when you build a named case. You can write the fields in any
order. A case declared with types alone still takes its values by position.

```hilen
Op {
    CreateList(id: Text name: Text)
    DeleteList(id: Text)
}

main {
    op = Op.CreateList(name: "Home" id: "list-1")
    if op is CreateList(id) {
        print(id)
    }
    op {
        CreateList(name) { print(name) }
        DeleteList { print("deleted") }
    }
}
```

In a match or an `is` condition, write the field names you want to use.
Write them in any order and leave out any you do not need. The case name
alone matches without binding any fields. Each selected field is available
in the body under its declared name. Named fields cannot be renamed or
matched against a nested case or a fixed value.

Enum labels in JSON use `snake_case`. When each case with data has named
fields or carries one ordinary struct, Hilen puts the label and fields in one
JSON object. The enum name gives the tag key. Use `tag` to choose another key
and `content` with a tag to put the data under a separate key.

`Op.CreateList(name: "Home" id: "list-1")` encodes as
`{"op":"create_list","id":"list-1","name":"Home"}`.

## Application libraries

The [web client](../libraries/web) supports plain HTTP through `web.http`
and encrypted connections through `web.https`. Use `web.http_at(host, port)`
for a custom HTTP port. `web.http(host)` uses port 80. Use `web.client_from_origin`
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
`socket.poll(seconds)?` blocks and can return `Idle` when its wait expires.
Use `socket.next.await?` to wait asynchronously for the next `WsMessage`.
Use `result = socket.next` as a `select` arm alongside a channel receive
or a timer. In the socket arm, `result!?` unwraps the selected result.
If another arm wins, the next read resumes from the bytes
already received, including partial frames and fragmented messages.
Handle `Closed` when the peer sends a close frame.
The [WebSocket tests](../tests/sources/websocket/main.hl) cover plain
and secure connections.

Set `HttpsClient.unix_socket` on an HTTP client to use a filesystem socket.
Use `JsonRpcSocket` for JSON-RPC requests and notifications over a
WebSocket, and `EventStreamDecoder.push` to read complete events from
chunks of a server-sent event stream.

After the TLS handshake, `TlsStream.try_read_into` reads without waiting.
It checks bytes already read by TLS before asking the caller to wait on
the socket descriptor.

The [log library](../libraries/log) has separate console and file formats.
Use `daily` to rotate files at midnight in UTC and `background` to queue
writes. Check the result of `flush` or `shutdown` for delivery errors.
The compiler supplies the source filename and line to `write`.

See the [runtime guide](runtime.md) for shutdown, tasks, text and child processes.

## Typed HTTP endpoints

Declare each endpoint in a package that the client and server both import.
`Endpoint<In, Out>` holds an HTTP method and a path. Its type arguments
describe the JSON request and response bodies.

```hilen
import web { Endpoint Method }

FriendRequest { email: Text }
Friends { names: [Text] }

ASK_FRIEND = Endpoint<FriendRequest, Friends> {
    method: Method.Post
    path: "/api/friends/request"
}
```

Export the endpoint and its body types from the shared package.
`client.call(ASK_FRIEND, FriendRequest { email: email }).await?` sends JSON
and gives a `Friends` value. The call uses the client's `json_error`
handler for unsuccessful HTTP responses. Use `web.Empty` as either type
argument when there is no body. For an endpoint with no input, use
`client.call(ENDPOINT).await?` or pass the typed path as the second argument.
Calls with an explicit `web.Empty {}` also work. A successful endpoint with
no output answers with an empty 204 response. A successful endpoint with
output answers with JSON and status 200.

Use `web.PublicRouter {}` for a service without caller lookup.
`router.on(ASK_FRIEND, ask_friend)?` registers a handler that takes a
`FriendRequest` and returns `Result<Friends, web.Failure>`.

For caller lookup, create a router with `web.Router<Caller> { caller: identify }`.
`identify` takes a `web.Request` and returns
`Result<Caller, web.Failure>`. Register a typed handler with
`router.on(ASK_FRIEND, ask_friend)?`. The compiler checks that
`ask_friend` takes a `Caller` and a `FriendRequest` and returns
`Result<Friends, web.Failure>`. The router matches the path pattern and
method, then calls `identify` once. If caller lookup succeeds, the router
checks the content type for a JSON input, decodes path values, and
decodes the JSON body in that order. Then it calls the handler.

Use the third type argument of `Endpoint` for named path segments.
It is a struct with one field for each name in the path.

```hilen
ListPath { id: I64 }

LIST_MEMBERS = Endpoint<web.Empty, Friends, ListPath> {
    method: Method.Get
    path: "/api/lists/:id/members"
}
```

Export `ListPath` with the endpoint. Call
`client.call(LIST_MEMBERS, ListPath { id: 42 }).await?`.
Register it with `router.on_empty(LIST_MEMBERS, list_members)?`. With
`PublicRouter`, the handler takes just a `ListPath`. For an endpoint with
no input and no named segments, the handler takes no arguments.
`on` passes the input followed by the path value when present.
With `Router<Caller>`, both registration methods pass the caller first.
The compiler checks the path type at the call and at handler registration,
along with the body types.

A path field can be `Text`, a whole number, or a type with
`serialize -> Text` and `static deserialize(value: Text) -> Result<Self>`
methods. For example, `db.Uuid` has these methods. The client
percent-encodes each nonempty field value as one segment. The server
decodes the segment before converting it to the field type. After caller
lookup, an invalid segment answers with a 404 `web.Problem`. Set
`invalid_path: web.Failure.Public(400 "invalid list")` on the endpoint to
change the response when a decoded value cannot convert to the field type.

Names in the path text are checked at router registration and on the
client's first use of that path and field layout. Registration and calls
return a text error for missing, unknown or repeated fields. Field order
in the struct can differ from segment order in the path.
An endpoint without named segments omits the third type argument.

Return `Err(web.Failure.Public(403 "forbidden"))` to send a status and a
message in a `web.Problem`. A `?` on a text error wraps it in
`web.Failure.Inner`. The router writes that text to standard error and sends
a 500 problem with the message `internal error`.

Use `router.plain(method, path, handler)` for a function from
`web.Request` to `Result<web.Response>`. Plain routes skip caller lookup.
Use `router.plain_params(method, "/invite/:code", handler)` to also pass
a map of decoded values. The handler takes the request and a
`[Text: Text]` with the value at `params["code"]`.
Use `router.plain_prefix("/auth/", handler)` to pass every request
whose path starts with `/auth/` to a request-only handler. A prefix
matches any method. The first matching registration handles the request.
An unknown path gives 404. A matching path with no matching method gives
405.

An endpoint with a JSON input gives 415 when the content type differs
from `application/json` and 422 when the body cannot decode to its
input type. The 422 response includes the request method, path, and JSON
decoder error in its `error` field.

Use `web.serve_router(listener, router).await?` to serve either router over
plain HTTP with one worker. Pass `web.ServeOptions { workers: 4 }` as the
third argument to change the worker count. Set `tls: Some(config)` for TLS
and `websocket: Some(route)` for a WebSocket route on the same listener.
Use `web.serve_routes` when you supply the HTTP handler as a callback.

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

Run `make db` to prepare `target/release-db` with an exact `crypto` version
in its manifest. Publish `crypto` before publishing `target/release-db`.
Use `libraries/db` for source builds with the local `crypto` checkout.
Publish the release folders for SQLite and PostgreSQL after their dependencies.
Publish the `db` and `postgres` versions pinned in `driver/db_command.hl`
before releasing a compiler that uses them for `hl db migrate`.

Check dependency versions and licenses before publishing. The
[distribution checklist](roadmap/portable-libraries.md#distribution)
covers signed indexes, old locks and release compatibility.
