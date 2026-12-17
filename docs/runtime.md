# Hilen runtime

## Text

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
last child handle kills and reaps a running child.

## System information and shutdown

Import `std.system` to read `system_info` and `build_info`. Two snapshots
give process usage through `cpu_percent_since`. One fully busy core counts
as 100 percent. Available memory on macOS includes inactive pages.

Call `watch_shutdown` to catch interrupt and termination signals. Check
`shutdown_signal` for a nonzero signal number and call `restore_signals`
after cleanup. Use `on_failure` for a process-wide unhandled error callback.
The callback runs once. Remove it with `clear_failure_handler`.
