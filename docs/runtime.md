# Hilen runtime

A [browser program](browser.md) can read selected or dropped files.
It cannot write local files, open native sockets or start child processes.

## Text

The [array and text proofs](verification.md) describe how the runtime
tracks initialized fields, storage shared by several texts and the last
release of a buffer.

Use `lowercase` and `uppercase` for Unicode case conversion. The
`characters` array contains one text value per Unicode code point.
Use `utf16_length` for offsets measured in UTF-16 units. The methods
`is_letter`, `is_digit`, `is_alphanumeric` and `is_whitespace` require
nonempty text. An empty search pattern leaves `replace` unchanged.

## Tasks and child processes

Import `std.thread` for `semaphore`. Hold a permit while using the resource.
Dropping the last copy returns the permit. Task cancellation is cooperative.
A false result from `wait_for` means the task timed out or cancellation
was requested. Only read the result after a successful wait.

Import `std.process` to use `start_process` or `Child.start`. The latter
accepts a working directory and environment overrides. Read both output
streams while the child runs so a full pipe cannot stall it. Close input
after the last write. Use `wait` to collect the exit code. Dropping the
last child handle kills and reaps a running child. Set `errors: "stdout"`
in `ProcessOptions` to send both streams to the same destination.

## Files and volumes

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

Import `std.system` to read `system_info` and `build_info`. Two snapshots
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
`std.time` reads timestamps with offsets. `std.net` supports both IP versions
and datagrams. Use `toml_document` in `std.toml` to edit keys and sections
while preserving the surrounding source.

## System scripts

Use `std.text` for `normalize_text` and `display_width`. The latter sums
code point widths. Use `Time.in_zone` from `std.time` for the offset of a
named zone at that instant. Use `parse_local_time` to turn a calendar date
and time in a named zone into a timestamp. It reports skipped and repeated
local times as distinct errors. The runtime reads [generated tables](../std/text_tables.c)
for Unicode and named zones. `make text-data` regenerates them from
[verified inputs](../std/data/inputs.mk).

`std.net` provides `unix_listen` and `unix_connect` for filesystem sockets.
The listener owner removes the socket path. `std.terminal` provides
`open_pty` with master and slave descriptors. A detached child started
with `std.process` can receive a signal as a group through `signal_group`
while the child is still active.
