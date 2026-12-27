# Full stack apps

[Shopping](https://github.com/hilen/shopping) is the first app that uses
Hilen for the client, the shared API and the server. This page lists the
changes that make such an app short to write. Each entry names the place
of the change and what it needs first.

## Language

- [x] A closure inside a method of a heap type keeps `self` weakly. Its
  call is skipped when the owner is gone. A method name passed as a
  callback already works this way. The change is in
  [closures](../../compiler/closures.hl) and the loan checks.
- [x] A method name is accepted as a callback when its parameters match
  the values of the callback, like `on_submit(save_name)` with
  `save_name(text: Text)`.
- [x] A hidden `a` or `b` of a closure is refused when that name is
  already visible, also when it is a parameter of the function around it.
- [x] A closure argument is written only in braces, like
  `rows.map { a.id }` and `transaction(conn) { apply(a, op) }`. A function
  or method name alone can still be passed. The compiler first gets a
  mode that lists or rewrites every bare closure. Then the compiler, std,
  the libraries, ui and the apps are rewritten. Then the bare form is
  refused. A closure in braces has to parse in every place of a value,
  also as a field value and as a middle argument.
- [x] A condition takes a pattern with `is`, like
  `if opened is Some(id)` and `if result is Err(why)`. The names hold the
  values inside the body.
- [x] The guard `id = opened else { return }` borrows the value when the
  code after it only reads the name. It moves the value only when that
  code takes ownership. A match on a field already follows this rule.
- [x] A name made by an assignment that nothing reads does not build.
  `_ =` drops a value on purpose. Parameters and loop counters are left
  out of the rule.
- [x] An enum case that declares field names is built with those names,
  like `Op.PutItem(id: item name: name)`. Building it by position is
  refused. A case with no names stays by position.
- [x] A pattern on a case with field names takes a field by its name, in
  any order. A field that is not named is left out. A name that is no
  field of the case is an error.
- [x] `?` turns an error into the error type of the function when exactly
  1 case of that type holds it. With `AppError { Other(Text) }`, a `?`
  on a text error gives `AppError.Other`.
- [x] A type parameter may stand in no field of its type, like
  `Endpoint<In, Out> { path: Text }`. The check is in
  [records](../../compiler/records.hl).
- [x] A method written in a parent type with no body is one a child type
  may fill in, with the same parameters. A child that leaves it out gets
  a method that does nothing or gives the default of its type. The rule
  for a child and its parent is in [parents](../../compiler/parents.hl).
- [x] The lexer reads hex numbers like `0xF2F2F6`.
- [x] `embed_folder("migrations")` gives every file of a folder as a name
  and its bytes, sorted by name, read at build time. The build cache
  notices a new or changed file in the folder.

## Errors of the compiler

- [x] A build reports every function that has an error. The checker
  records the error, marks the function as failed and goes on. An error
  that only follows from a failed function is not shown. The work is in
  the function check of [bodies](../../compiler/bodies.hl).
- [x] An error is a record with file, line, column and message. The 2
  functions that make every error put it into the list of the build. The
  language server reads the fields of the record.
- [x] A move out of a field of a heap value is reported at the line that
  moves it and names the field. Today the line of the caller is named.
- [x] The message "changes an array" is shown only for a method that
  changes an array.
- [x] A token the parser does not expect is reported with its text and
  with what was expected. Today its number is named.

## Standard library

- [x] `text.number` is a template over the number types, like
  `port: I64? = text.number`. It gives `None` when the text does not fit
  the type and `F64?` when no type is asked.
- [x] `from_env<T>` in `std.system` fills a struct from the environment,
  like `from_json` does from JSON. The field `database_url` reads
  `DATABASE_URL`. A field default is the fallback. The error names every
  missing or wrong variable at once.
- [x] `Broadcast<T>` gives each message to every live receiver.
  `subscribe` gives a receiver, and a dropped receiver leaves by itself.

## Libraries

- [x] `web` gets 1 value per endpoint, `Endpoint<In, Out>`, with the
  method and the path. The client calls it with `client.call`. The
  server gives it a function with `router.on`. The compiler checks both
  sides against the 2 types. Needs the type parameter change and the `?`
  change.
- [x] `web` gets a router. It takes endpoints and plain routes by method
  and pattern. It holds 1 function that makes the caller from a request,
  and each endpoint function gets that caller and its input. An endpoint
  function gives `Result<Out, web.Failure>`. A failure carries a status
  and a message, or an inner error.
- [x] `socket.next` in `web` is an async read of a WebSocket that can
  stand in a `select`.
- [x] `db.migrate_folder` applies embedded SQL files inside the program.
  It applies each file that is not recorded in its own transaction and
  checks the digest of the recorded ones. It reads the history tables
  that `hl db migrate` writes. `hl db migrate` is rebuilt on the same
  function. Its callers need `embed_folder`.
- [x] `db` gets `first<T>` beside `mapped<T>`. It gives the first row or
  `None`.
- [x] `postgres.temporary` starts a private PostgreSQL in a temp folder
  and gives its connection URL. The instance stops and the folder is
  deleted when the value is dropped.

## Views

These are changes of the [ui](https://github.com/hilen/ui) package.

- [x] `View` gets 1 method that runs work off the main thread and hands
  the result to a method of the view on the main thread. It returns a
  token that cancels the answer. Needs the closure and callback changes.
- [x] Every event of a view is an `on_...` method that takes a callback.
  The event channels of the views go. `UIEvent` carries the events
  inside the package. Needs the closure and callback changes.
- [x] `View` declares its hooks, like `setup` and `arrange`, as methods
  with no body, and the package calls them directly. The lookups by name
  go. Needs the parent method change.
- [x] `ModalLayer` lays out its other children against the box of its
  card. A dialog then uses a stack or `place` rules and has no `arrange`.
- [x] `scene.tap(view)` taps the middle of a view on screen in a test.
- [x] [gm](https://github.com/hilen/gm) gets a color maker from a hex
  number, and ui gets a maker for a light and dark pair. Neither can
  fail, so a theme can be a constant. Needs hex numbers.

## Projects and tools

- [x] A root `hilen.toml` with a `[workspace]` table names the member
  folders and holds 1 `[dependencies]` table. A member only names what
  it uses. The repo has 1 lock file, and a build or test at the root
  covers every member.
- [x] The root manifest holds the bundle id, the team id, the version
  and the build number of an app. The driver uses them for the bundle
  and the upload. `build_info` gives them to the code of every member.
- [x] `hl build <folder>` builds a package. A bare first word is only a
  command. A path that ends in `.hl` still runs.
- [x] `hl new <name>` makes a package. `hl new <name> --app` makes a
  workspace with `api`, `server` and `app`, wired with 1 endpoint, 1
  migration and 1 screen. A test builds the result of both forms.
- [x] A guide builds a full app step by step from the project that
  `hl new --app` makes.

## Shopping

- [ ] Shopping takes its libraries from the registry by version. The
  registry first needs `uuid`, `apns`, `auth`, `secrets` and `clipboard`.
- [x] Shopping is written in plain Hilen on the entries above. It does
  not follow the [verbatim port rule](verbatim.md). What a user sees,
  the paths and JSON of the server and the stored data stay the same.

## Not planned

- `web` keeps text errors.
- SQL keeps `$1`, `$2` and a list of `bind` values.
- A method that nothing calls keeps building.
- A template type cannot have a parent.
- A table names its cells by a text.
- A method with a block body and no `->` gives the value of its last
  line.
