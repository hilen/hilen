# Hilen

## Platform scope

Keep all Hilen work on macOS ARM64 unless the user explicitly requests another target. This includes planning, development, builds, tests, benchmarks, app checks, and deployments. An instruction like “everywhere” stays within that scope. A compiler rollout covers the macOS environments on m1, m5, and kotik. On m1, run builds and tests through `far`.

## Repository rules

- Every example must finish and exit on its own. It must not wait for
  user input, an external client or a manual stop.
- Fix broken examples without asking. Keep what each example demonstrates
  and run it to verify the fix. If the compiler or standard library is at
  fault, fix it there.
- Fix each misspelling flagged by `typos` everywhere it occurs in the
  example and say what changed.
- Make other changes in `examples` only when the user asks.
- When the user asks for a push of other changes, the edits of the user in
  `examples` go into that push too. First hl builds each changed example.
  If an example still fails after repair, stop before pushing and say
  which example fails and why. Edits in `examples` alone are never a reason
  to commit or push.
- A test keeps the Hilen programs it needs in the test itself or in
  `tests/sources`, never in `examples`.
- After a pull changes Hilen, verify the installed compiler before using the
  updated libraries. After a compiler, runtime, standard library or language
  server change passes its tests, install the same revision in every local
  development environment and builder account within the platform scope above.
  Run `make install` on local build hosts and `far make install` for builders.
  Check which host and install path each call updates. Verify the compiler on
  the path used by every shell and by CodeLoom for Play, Run and the language
  server. Follow the shared Hilen skill's installed compiler rules.
- The install alone is not the whole deploy. A language server keeps the program
  it started with, so right after the install every server of Hilen that runs is
  replaced by a new one, with no question. `pgrep -fl 'hl lsp'` on the work
  machine lists them, each one belongs to an open codeloom.
  `hilen-inspect --app <id> app restart-server hilen` starts a new server in
  place of the old one in that codeloom, and the window stays open.
  `hilen-inspect apps` lists the ids. The deploy is done when the newest log
  of codeloom has `hilen starts again` and then `the server hilen is ready`, and
  `pgrep` lists no server from before the install.
- A change of `std` puts its C into a new folder of `~/.cache/hilen/c` for the
  account running the language server. The new Hilen server deletes the old
  folder at its first request for C. clangd still knows the old folder, so after that
  request every tab of a file from the old folder is closed, and
  `hilen-inspect --app <id> app restart-server c` starts a new clangd. The
  deploy is done when the newest log of codeloom has `the server clangd is
  ready` after that.
- For routine pushes, run `make check`. It runs `hl fmt` before the smoke test.
- Run `make check-full` only for major compiler changes.
- Every struct and enum of C is defined with its name in 1 place, in the
  headers and C files of `std` and in the C that hilen writes:
  `typedef struct Array { ... } Array;` and
  `typedef enum Option_Case : uint8_t { ... } Option_Case;`. The constants of
  an enum are in capitals, like `OPTION_SOME`, and C code names a case by its
  constant, never by its number. Never a separate
  `typedef struct Array Array;`, never `struct Array { ... };` with no
  typedef, and never `typedef struct { ... } Array;` with no name after
  `struct`. A header that uses a type of another header includes that
  header. When 2 headers would include each other, the function that needs
  both goes into the one that includes the other.
- C never has a prototype of a function or a declaration of a type that a
  header can give. This holds for the C that hilen writes and for the C of
  `std`. The C includes the header instead, like `<math.h>` for `sqrt` and
  `pow`. An `import C` block names the headers of what it holds, like
  `import C "sqlite3" <sqlite3.h> {`. The structs and functions that the C
  files of a project share stand in 1 header named like the project, like
  `app.h`, and a library has 1 of its own, like `gm/gm.h`.
- Group methods and helpers with their type in the generated C.
  Each struct that needs cleanup has a typed drop function, also for 1 line.
  Helpers that any program can need stand in `std/values.h`, and the C of a
  program holds no code that nothing uses. Another helper of 1 line is
  `static inline`, and functions of `import C` are called directly. The test
  `hilen_writes_no_function_of_1_line` checks it. A function written in the
  Hilen source keeps its own head however short it is.
- Functions, variables and constants keep their Hilen names in the C, and a
  name that C or `std` already has gets `_2`. A name the compiler makes
  itself starts with `h_` or is a short word with a number, like `t12`. A new
  one goes into `writer_name` of `compiler/spelling.hl`.
- The source of the compiler uses only what the seed in `bootstrap/compiler`
  knows, so no `x--` and no `lowercase` on a text.
- `hl compare` weighs a change of the C that hilen writes before it goes
  into the compiler. Copy a C file of `target/.c/<name>/` to
  `<file>.<label>.c`, change it, and run
  `far hl compare <file.hl> <file>.<label>.c`. Each variant is built
  like the program in the profile `release`, and the table says whether it
  prints the same, the instructions of `main` and of all the code, the
  bytes of the program and the best time of 5 runs. `--asm <folder>`
  writes the disassembly of each one for a diff.
