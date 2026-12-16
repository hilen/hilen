# Math

Rules for an agent that works in this repo.

- An agent writes, changes, moves or deletes a file in the folder `examples`
  only when the user asks for it, and then does it with no refusal. It never
  touches an example on its own, also not for a new feature, a rename or a
  failed test. When a change breaks an example, the agent says which one and
  why, and leaves the file as it is.
- A misspelled word in an example, one that `typos` flags, is the 1
  exception. The agent fixes it on its own, in every place the example uses
  it, and says what it changed.
- When the user asks for a push of other changes, the edits of the user in
  `examples` go into that push too. First math builds each changed example.
  When one does not build, the agent pushes nothing, says which example fails
  and why, and stops. Edits in `examples` alone are never a reason to commit
  or push.
- A test keeps the Math programs it needs in the test itself or in
  `tests/sources`, never in `examples`.
- Every change of the compiler, of the language server or of the standard library
  is deployed at once, with no question: after the tests of the change pass, run
  `far cargo install --path . --locked` in this repo. It replaces
  `~/.cargo/bin/math` of the far account on kotik, the program codeloom runs for
  Cmd R and as the language server.
- The install alone is not the whole deploy. A language server keeps the program
  it started with, so right after the install every server of Math that runs is
  replaced by a new one, with no question. `pgrep -fl 'math lsp'` on the work
  machine lists them, each one belongs to an open codeloom.
  `hilen-inspect --app <id> app restart-server math` starts a new server in
  place of the old one in that codeloom, and the window stays open.
  `hilen-inspect apps` lists the ids. The deploy is done when the newest log
  of codeloom has `math starts again` and then `the server math is ready`, and
  `pgrep` lists no server from before the install.
- A change of `std` puts its C into a new folder of `~/.cache/math/c` of the
  far account on kotik. The new server of Math deletes the old folder at its
  first request for C. clangd still knows the old folder, so after that
  request every tab of a file from the old folder is closed, and
  `hilen-inspect --app <id> app restart-server c` starts a new clangd. The
  deploy is done when the newest log of codeloom has `the server clangd is
  ready` after that.
- The gate is `make check`: typos, rustfmt, clippy and the tests.
  `.githooks/pre-push` runs it on the folder as it is before every push,
  untracked files too, through `far` on a machine with no cargo. A new clone
  turns the hook on with `git config core.hooksPath .githooks`.
- Every struct and enum of C is defined with its name in 1 place, in the
  headers and C files of `std` and in the C that math writes:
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
  header can give. This holds for the C that math writes and for the C of
  `std`. The C includes the header instead, like `<math.h>` for `sqrt` and
  `pow`. An `import C` block names the headers of what it holds, like
  `import C "sqlite3" <sqlite3.h> {`. The structs and functions that the C
  files of a project share stand in 1 header named like the project, like
  `app.h`, and a library has 1 of its own, like `gm/gm.h`.
- Group methods and helpers with their type in the generated C.
  Each struct that needs cleanup has a typed drop function. Only a table
  that needs a drop callback gets an adapter. Keep both even for 1 line.
  Inline other 1-line helpers and call `import C` functions directly.
  A table names the callbacks of `std`
  with the table of what an element holds in `.inner`. The test
  `math_writes_no_function_of_1_line` checks it. A function written in the
  Math source keeps its own head however short it is.
- `math compare` weighs a change of the C that math writes before it goes
  into the compiler. Copy a C file of `target/.c/<name>/` to
  `<file>.<label>.c`, change it, and run
  `far math compare <file.math> <file>.<label>.c`. Each variant is built
  like the program in the profile `release`, and the table says whether it
  prints the same, the instructions of `main` and of all the code, the
  bytes of the program and the best time of 5 runs. `--asm <folder>`
  writes the disassembly of each one for a diff.
