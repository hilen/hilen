# Hilen runtime

A [browser program](browser.md) can read selected or dropped files.
It cannot write local files, open native sockets or start child processes.

## Shared standard library code

On the five Arm64 targets, the [driver](../driver/portable_std.hl)
uses a single portable archive for arrays, dictionaries, text, callbacks,
number and value formatting, Unicode tables and time zone tables. Its cache
is under `$XDG_CACHE_HOME/hilen/standard` or `~/.cache/hilen/standard`.
A cache miss requires Clang with all three library targets. Copy the
matching archive to reuse it on another build host.

Each target selects the same Arm64 object. The driver converts its
format when needed and adds `standard.o` to the target runtime archive.
The remaining runtime sources compile for that target. Allocation, decimal
parsing and failure reporting go through runtime functions. The compiler
can still generate code for standard Hilen modules and generic calls.

See [the portability tests](roadmap/portable-libraries.md#evidence-and-limits)
for the scope of the five target run.

## Window and rendering services

The [window interface](../std/window.h) and [graphics interface](../std/graphics.h)
declare the runtime calls available to portable libraries. Platform handles
stay inside the native implementations. Windows uses Win32. Android creates
a drawing surface on the activity thread and waits for its size before rendering.

The [linker](../driver/graphics.hl) searches for static graphics archives.
Set `HILEN_GRAPHICS_RUNTIME` to their root. Desktop macOS and Linux use
the root directly. The cross builds use `windows`, `android`, `ios` or
`ios-simulator` under that root. The Windows and Android window services
are part of the target runtime.

## Clipboard and certificate trust

The [clipboard runtime](../std/clipboard.c) handles text, PNG images and
file lists. Apple and Windows apps use the system clipboard. Linux apps talk
to the local X server or a Wayland compositor with data control support.
The app must stay alive to serve a Linux clipboard selection until another
owner takes it. No external clipboard command is required.

Android apps share file and image snapshots through a read-only content
provider. A file pasted from another app becomes a copy in the app cache.
Clipboard access waits for the first window focus.

Android and iOS use platform trust for server certificate chains by
default. The TLS library also checks the host name. An explicit certificate
bundle overrides platform trust.

## Text

The [array and text proofs](verification.md) describe how the runtime
tracks initialized fields, storage shared by several texts and the last
release of a buffer.

Use `lowercase` and `uppercase` for Unicode case conversion. The
`characters` array contains one text value per Unicode code point.
Use `utf16_length` for offsets measured in UTF-16 units. The methods
`is_letter`, `is_digit`, `is_alphanumeric` and `is_whitespace` require
nonempty text. An empty search pattern leaves `replace` unchanged.

`text.number` parses a number and returns an optional value. It gives
`F64?` without a type context. Write `port: U16? = text.number` or
`text.number<U16>()` to choose another number type. Integer types accept
decimal digits with an optional leading sign. Unsigned types reject a minus
sign. Invalid text and values outside the integer type's range give `None`.
Integer parsing is exact through 128 bits. The floating-point forms accept
decimals, exponents, `inf` and `nan`. A finite value that overflows `F32`
gives `None`. Trim the text first if it may contain surrounding whitespace.

## Environment

Import `std.system` to use `from_env<Config>()`. It returns
`Result<Config>`, where `Config` is a struct. A field named
`database_url` reads `DATABASE_URL`. Add `[rename: "DB_URL"]` to the field
to use an exact variable name.

Fields can hold `Text`, `Bool`, a number or an optional form of one of
these types. Text keeps its value as written, including an empty value.
Booleans accept `true` and `false`. Numbers use `text.number`. A set
variable takes precedence over the field default, even when its value is
invalid. An absent variable uses the field default if declared, or `None`
for an optional field. The error lists all absent required variables and
invalid values in field order. After validation, if any field needs its
default, the builder evaluates all declared defaults before applying the
values read from the environment.

## Tasks and child processes

Import `std.thread` for `Broadcast<T>`. Declare a value of that type with
`Broadcast.new`, then call `subscribe` for each reader. Each
`BroadcastReceiver<T>` has a separate queue. `send(value)` copies the value
to the subscribers present when the send starts and still subscribed when
it queues the copies. Each receiver reads its messages in queue order.
A send with no subscribers succeeds. Messages have no replay for later
subscribers.

Use `receive.await` in an async function, `receive.join` in an ordinary
function, or `try_receive` to poll once. A receiver's `receive` can also
be an arm of `select`. Cloning a receiver shares its queue. Dropping its
last handle removes the subscription and frees its unread messages.
`close` wakes every receiver. Existing receivers can drain queued messages
before receiving `None`. After close, new receivers return `None` and
`send` returns false. Use the same thread-safe value types as for `Channel<T>`.

Import `std.thread` for `semaphore`. Hold a permit while using the resource.
Use `permit.release()` to end that handle's lifetime. The last copy returns
the permit. Use `guard.unlock()` to release a mutex guard.

Task cancellation is cooperative.
A false result from `wait_for` means the task timed out or cancellation
was requested. Only read the result after a successful wait.

Import `std.process` to use `start_process` or `Child.start`. The latter
accepts a working directory and environment overrides. Read both output
streams while the child runs so a full pipe cannot stall it. Close input
after the last write. Use `wait` to collect the exit code. Dropping the
last child handle kills and reaps a running child. Set `errors: "stdout"`
in `ProcessOptions` to send both streams to the same destination.

## Files and volumes

Use `embed_text("file.txt")` for text or `embed_bytes("file.bin")` for bytes
read at build time. `embed_folder("migrations")` gives an array of
`EmbeddedFile` values from `std.file`. Each entry has a filename in
`name: Text` and the file bytes in `data: [U8]`. The compiler includes
direct regular files in name order and skips subfolders and symbolic links.
A folder with no regular files gives an empty array. All three calls take
a string literal path relative to the source file. A missing path is a
build error.

Import `std.file` for `open_folder(path)?`. Call `next?` to read one name at
a time in directory order. `None` means the end of the stream. A read error
returns `Err`. Use `read_folder` for a sorted list.

`file_info` follows links. `entry_info(path)?` inspects the entry itself.
It reports size, allocated bytes, device, inode, link count, modification
time in nanoseconds and the folder and link flags. On native Linux and
macOS, `remove_checked` walks an absolute path without following directory
links. It checks the device, inode and kind before removal. For files it
also checks the modification time. The check and removal are separate
system calls. The caller decides which paths may be removed.

Use `mounted_volumes?` from `std.system` on Linux and macOS for mount paths,
filesystem types, device identifiers, capacity and available space.
Keep the path from `program_path?` before replacing a running executable.
`can_replace_file` checks whether a sibling temporary file can be created
and removed. `replace_file` writes to a sibling and renames it over the
regular file, preserving its access bits.

## System information and shutdown

Use `application_data_folder` from `std.file` for persistent app data.
It creates the folder and honors `HILEN_DATA_DIR`. On iOS it uses
Application Support and can reopen a legacy folder in Documents.

Import `std.system` to read `system_info` and `build_info`. The latter
includes the bundle id, team id and build number as text. It uses empty
text for unset fields. See [Workspaces](packages.md#workspaces) for shared
app settings.

Two system snapshots
give process usage through `cpu_percent_since`. One fully busy core counts
as 100 percent. Available memory on macOS includes inactive pages.

Call `watch_shutdown` to catch interrupt and termination signals. Check
`shutdown_signal` for a nonzero signal number and call `restore_signals`
after cleanup. Use `on_failure` for a process-wide unhandled error callback.
The callback runs once. Remove it with `clear_failure_handler`.

## Errors that stop a program

An error of the program itself names its file and line, like
`main.hl:4: the index 7 is out of range of an array of 3 elements`.

Too deep recursion ends with `error: the recursion is too deep, the stack is
full` and exit code 1 on macOS and Linux, in `main`, in a thread and in a task.
It names no line, and the callback of `on_failure` does not run. On Windows,
on a phone and in a browser it is a crash of the system.

A `Result` that nothing reads does not build. Write `_ =` in front of the call
to drop it on purpose.

## Scripts

Use `Child.launch` with `ProcessOptions` for separate input, output and error
streams. Each accepts `pipe`, `inherit`, `null` or a file path. A detached
child needs three explicit streams without pipes and survives handle release.

Use `std.terminal` for raw input, timed reads and terminal size. Use `std.file`
for temporary paths, directory trees, glob patterns and file locks.
On macOS, `watch_folder` watches a directory recursively. `watch_file`
watches its parent so it can also report atomic saves. Poll `try_next` for
modifications, structural changes, and requests to rescan after missed
events. Dropping the last handle stops the watch.
`std.time` reads timestamps with offsets. `std.net` supports both IP versions
and datagrams. Use `toml_document` in `std.toml` to edit keys and sections
while preserving the surrounding source. Use `format_toml` to format a
whole document while keeping comments and key order.

## System scripts

Use `std.text` for `normalize_text` and `display_width`. The latter sums
code point widths. Use `Time.in_zone` from `std.time` for the offset of a
named zone at that instant. Use `parse_local_time` to turn a calendar date
and time in a named zone into a timestamp. It reports skipped and repeated
local times as distinct errors. The runtime reads [generated tables](../std/text_tables.c)
for Unicode and named zones. `make text-data` regenerates them from
[verified inputs](../std/data/inputs.mk).

`std.net` provides `unix_listen` and `unix_connect` for filesystem sockets.
The listener owner removes the socket path.
Use `TcpStream.try_read_into` for a nonblocking byte read. It returns
`Some(count)` when the read completes and `None` when it would block.
Use `net_wait` to wait for socket readiness. A count of zero with a
nonempty buffer means the peer closed its end of the stream.
`std.terminal` provides `open_pty` with master and slave descriptors.
A detached child started
with `std.process` can receive a signal as a group through `signal_group`
while the child is still active.
