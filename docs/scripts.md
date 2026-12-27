# Hilen scripts

Start a script with `#!/usr/bin/env hl`, leave a blank line and write a
`main` block. Give the script a `.hl` suffix. Run it with
`hl path/to/script.hl` or make it executable and run it directly. Both
forms pass every argument after the filename to the script and keep the
caller's working folder. For a script with another suffix or no suffix,
use `hl run path/to/script -- arguments`.
The compiler prints no timing line in script mode.

Import `std.system` and read `script_path` to locate files next to the script.
It gives the absolute source path when Hilen runs the script.

The nearest `hilen.toml` above the real script path supplies the project
settings and dependencies. Scripts share ordinary Hilen files beside the
manifest and under `src`. Each script has its own `main` and runs independently. Without a
manifest the script stands alone.

Compiled scripts live under `hilen/scripts` in the user's cache folder.
Hilen reuses a build while its sources, libraries, settings, C headers and
compiler stay the same. The clock macros of C, like `__TIME__`, do not count,
so a program that reads its `build_info` keeps its build and reports the time
of that build.

## Arguments

Read `args` for the raw list or use `cli<Args>()?` to fill a struct.
A typed assignment can supply the type for `cli()?`. A script with no
arguments can skip parsing.

- Ordinary fields take positional values in declaration order.
- A field with an optional type or a default can be omitted. A final list
  collects remaining words. Use `--` before words that look like options.
- `Named<I64>` reads an integer option. `Named<Text?>` reads an optional
  text option. A named list accepts repeated options.
- `Flag` gives a boolean. It is false when absent.
- An underscore becomes a dash in a long option. The first letter gives
  the short option unless another option shares it or it is `h`.
- `-h` and `--help` print usage, comments above fields and defaults.
  An enum selects a subcommand. A case can hold a struct with its own options.

See [arguments and flags](../examples/system/cli.hl) and
[subcommands](../examples/system/subcommands.hl).

## Commands and exit codes

`run` shares the terminal and returns the exit code. `capture` reads no input
and returns `code`, `output` and `errors`. Both report a launch failure as
`Err`. A process that starts and exits with a nonzero code still returns
that code. The `_with` forms take a working folder and environment overrides
for the child.

A final `U8` in `main` sets the exit code. A normal return without a value
exits with zero. In `main`, `?` reports an error or missing optional value
and exits with code 1.

See [processes](../examples/system/process.hl), [paths](../examples/system/paths.hl)
and [host information](../examples/system/host.hl).
