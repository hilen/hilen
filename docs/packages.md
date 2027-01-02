# Hilen packages

See [Databases](databases.md) for the database commands.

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

Local source paths and local library files are for development. Release
builds, `hl fly` and `hl publish` require exact registry versions. This
includes disabled features and test dependencies. A release executable
can inherit a registry version from its workspace. A published library
must declare each version in its own manifest. Publish dependencies first,
refresh the lock file and verify a release build from a clean cache.

Rebuild compiled libraries from source with the same compiler as the
application. Rebuild dependencies first. The binary interface is unstable.
If a registry release lacks a compatible universal binary, select a new
release. A development build can use a local source checkout.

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

## Portable libraries

Build the library once with `hl build`. The resulting `.hllib` contains
one compiled object per architecture, `arm64`, `x86_64` and `wasm32`.
During development, use `lib = "libs/geo.hllib"` to link a local binary.

The same `arm64` object can serve macOS, Linux, Windows, iOS and Android.
The linker adapts its file format for Apple and Windows. Each system
still needs its own app build and runtime. The app compiler can specialize
public generics for the types the app uses.

Keep operating system calls in the runtime. A portable build rejects
`os` and `arch` conditions, platform-specific binary dependencies and
library manifests with a platform list or an operating system filter
on a dependency. The driver also checks native imports in the library
and its compiled dependencies. See [the checks and their limits](roadmap/portable-libraries.md#what-works).

The driver checks package names, dependency signatures and the library
binary interface before linking. Rebuild incompatible dependencies first.

### Registry binaries

The client checks the signed index, file checksums and the package interface.
It requires `universal.hllib` and checks each dependency before choosing the
object for the application. A missing or incompatible binary stops the build.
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
native archives. The [runtime](runtime.md#window-and-rendering-services)
selects the window and rendering services for each target. The
[browser runtime](browser.md#graphics-and-input) supplies window,
rendering and view services for WebAssembly objects. The
[graphics tests](roadmap/graphics.md#what-runs) use local binary-only
releases. Check the registry separately for public availability.

- [window](https://github.com/hilen/window) 0.3.3 provides windows, display sizes, pointer events and key presses and releases.
- [gpu](https://github.com/hilen/gpu) 0.3.3 renders to a window or an offscreen texture.
  The [triangle](https://github.com/hilen/gpu/tree/main/examples/triangle) uses both packages.
- [images](https://github.com/hilen/images) includes its codecs in the portable object.
  Run `make images` in its checkout to prepare the C source.
- [typeset](https://github.com/hilen/typeset) uses images for bitmap glyphs.
  Stage images in the local registry first. Run `make typeset` to prepare
  the text layout and shaping sources.
- [ui](https://github.com/hilen/ui) 0.2.3 provides views, layout, input, text, images and visual tests.
  The [counter](https://github.com/hilen/ui/tree/main/examples/counter) depends only on `ui`.
  See [running view tests](https://github.com/hilen/ui#run-the-tests) for previews and screenshots.

From the compiler repo, `make view-tests` builds the [registry test](../tests/registry/views)
with the installed `hl`. Run `tests/registry/views/target/views` to check layout,
taps and offscreen rendering. The first build downloads the pinned releases.

## Library guides

Keep local library checkouts side by side under `../libs` relative to the compiler repo.
Each package declares its own dependencies in `hilen.toml`. Native builds also need [tooling](https://github.com/hilen/tooling) in that directory.

[db](https://github.com/hilen/db), [sqlite](https://github.com/hilen/sqlite), [postgres](https://github.com/hilen/postgres).

[web](https://github.com/hilen/web), [tls](https://github.com/hilen/tls), [apns](https://github.com/hilen/apns).

[crypto](https://github.com/hilen/crypto), [jwt](https://github.com/hilen/jwt), [otp](https://github.com/hilen/otp), [uuid](https://github.com/hilen/uuid).

[archive](https://github.com/hilen/archive), [diff](https://github.com/hilen/diff), [formats](https://github.com/hilen/formats), [html](https://github.com/hilen/html), [mail](https://github.com/hilen/mail), [pdf](https://github.com/hilen/pdf), [plist](https://github.com/hilen/plist).

[log](https://github.com/hilen/log), [regex](https://github.com/hilen/regex), [xml](https://github.com/hilen/xml).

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

See the [runtime guide](runtime.md) for shutdown, tasks, text and child processes.

## Supported platforms

Omit `platforms` for portable libraries. This lets a library work on new
targets without editing its manifest. Keep operating system filters out
of library dependencies too.

An app can limit where it runs. Set `platforms = ["linux"]` under
`[package]` in `hilen.toml` for a Linux app. Use a list such as
`["macos", "windows"]` for several platforms.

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
Each release contains the manifest, `universal.hllib` and a signed index
of checksums. The archive embeds Arm64, x86-64 and WebAssembly objects
and any interface headers. The default upload also includes the sources.
Give each source file a unique name. Use the runtime for system services.

The interface in a `.hllib` file marks a parameter whose function goes to
another thread, like `&run` or `&self` for the method receiver, and a function that gives a value with a `Weak`
in it, with a bare `&`. An `hl` older than these marks cannot read such a
library.

An exported method keeps its default arguments even when the package
exports only selected methods of that type. The compiler resolves the
generated default arguments inside the same archive.

Use `hl publish --binary-only geo` to omit separate Hilen source files.
Public generic definitions can still contain source code. Inspect the
exported interface before publishing.

Each signed release is immutable. Use a new version for every replacement.

## Prepare the official packages

Run `make package-libraries` to prepare portable C inputs and release
folders. The `portable-c` field names a file under `native`. The compiler
builds it with the Hilen code for each object target. The optional
`portable-cpp` field names a separate C++20 file under `native`. Provide
a C interface and keep the source self-contained. The driver compiles
without C++ standard library headers, exceptions or runtime type information.
Put `lld` and `llvm-objcopy` on the build host's search path. The driver
combines the objects and checks their imports before packaging. Universal archives
can carry the interface headers needed by dependent libraries. Use
`make package-scripts` for the regular expression and XML inputs alone.

For a library with a separate native build, set `portable-object` in
`[package]` to the base name of the object files. For example, the name
`codecs` selects `native/codecs-arm64.o`, `native/codecs-x86_64.o` and
`native/codecs-wasm32.o`. Prepare all three before building the library.
The driver checks the object formats and links each object with the
matching Hilen code. Consumers need a compiled archive. Publish these
packages with `--binary-only`.

The [database targets](https://github.com/hilen/db/blob/main/packages.mk), [secure package tests](https://github.com/hilen/tls/blob/main/tests/secure/packages.mk)
and [document tests](https://github.com/hilen/formats/blob/main/tests/documents/packages.mk) show the
dependency order and which manifests require versioned copies. Use a
fresh local `HILEN_REGISTRY` for verification. A binary-only upload takes
the project folder without a separate native folder. When including sources,
also provide all declared portable C and C++ files.

Stage Telegram with exact versions of archive, crypto, tls and web.
Copy `layer239.schema` alongside the Hilen sources when building the
release. The compiler embeds the schema in the library. A binary-only
consumer needs only the archives. The clipboard package requires a
runtime with clipboard services.

Run `make db` to prepare `target/release-db` with an exact `crypto` version
in its manifest. Publish `crypto` before publishing `target/release-db`.
Use `../libs/db` for source builds with the local `crypto` checkout.
Publish the release folders for SQLite and PostgreSQL after their dependencies.
Publish the `db` and `postgres` versions pinned in `driver/db_command.hl`
before releasing a compiler that uses them for `hl db migrate`.

Check dependency versions and licenses before publishing. The
[distribution checklist](roadmap/portable-libraries.md#distribution)
covers signed indexes, old locks and release compatibility.
