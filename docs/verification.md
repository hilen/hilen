# Checking array and text memory safety

Hilen has an experimental [output checker](../tests/verification/output/checker/main.hl)
and separate proofs of runtime and compiler code. Regular builds do not
require these checks. A successful run covers the checked functions under
their stated conditions. The [roadmap](roadmap/array-safety.md) lists the
work needed to make a claim about a whole executable.

## Run the checks

Use m5 for verification from m1. The macOS builder runs the native Arm64
release of [VeriFast 26.10](https://github.com/verifast/verifast/releases/tag/26.10)
at `/usr/local/bin/verifast`. Run all three data layouts there.
`verify-layout` checks the [runtime layouts](../tests/verification/layout.c)
with the host compiler and Clang. It checks ten target configurations
for WebAssembly, Linux, Windows, macOS, iOS and Android. The target checks
compile the assertions without linking or running a program.

From the Hilen root, build the driver on m5. Check that the build succeeds
before running the proofs.

```sh
far --on mac-arm64 target/vf-mac/hl -O0 driver
```

```sh
far --on mac-arm64 make -j8 HILEN_TEST_COMPILER=driver/target/driver verify-array verify-text
far --on mac-arm64 make HILEN_TEST_COMPILER=driver/target/driver verify-compiler
far --on mac-arm64 make HILEN_TEST_COMPILER=driver/target/driver verify-output
```

### Prepare a fresh m5 build folder

The local bootstrap compiler in `target/vf-mac` comes from the installed
Hilen compiler on m5-linux. Build the compiler sources there and transfer
the generated C and headers. Compile them with the macOS runtime sources.
Check each command before continuing.

```sh
far --on linux-arm64 make regex crypto
far --on linux-arm64 hl -O0 driver target/verification/mac-seed
far --on mac-arm64 mkdir -p target/vf-mac
far --quiet --quick --on linux-arm64 sh -c 'cd target/verification/mac-seed && tar -czf - program.c program.h std/*.h' |
    far --quiet --quick --on mac-arm64 tar -C target/vf-mac -xzf -
far --on mac-arm64 sh -c 'cc -std=c23 -pthread -Wl,-dead_strip,-stack_size,0x4000000 -iquote target/vf-mac/std -iquote . target/vf-mac/program.c std/*.c -lm -o target/vf-mac/hl'
```

### Local builds

Run from the root of the repository. The [Makefile](../Makefile) uses
[VeriFast](https://github.com/verifast/verifast) on the path or gets the
[pinned version](../tests/verification/verifast.nix) with Nix. The output
checker also uses [Clang](https://clang.llvm.org/) to read generated code.
Build the compiler first and check that the build succeeded.

```sh
make regex crypto
hl -O0 driver
```

Use that compiler for the programs under test.

```sh
export HILEN_TEST_COMPILER="$PWD/driver/target/driver"
make -j8 verify-array verify-text
make verify-compiler
make verify-output
```

The [proof runner](../tests/verification/checks.mk) checks the `ILP32`,
`Linux64` and `LLP64` data layouts. They differ in the sizes of integers
and pointers. These are proof targets. The example programs run on the
build host. Each `.cases` file also names deliberate changes and the
function where the proof must fail. Inspect the generated proof inputs
and individual logs in `target/verification`. Change the source and proof
templates when a check fails. The files under `target` are generated.

## What each check covers

The compiler emits ownership information on request. For example, run

```sh
hl c --ownership examples/basics/text/methods.hl
```

The first line is `ownership 2`. Parameter and cleanup rows come before
`end ownership`. The remaining source must match ordinary `hl c` output.
The [checker](../tests/verification/output/checker/ownership.hl) derives
the expected rows from the generated program and compares the complete list.
Use `checker ownership FILE` for a source file or project directory.
Use `checker headers driver` to check the expanded method names and
`checker records driver` to check cleanup separately.

- `verify-array` checks [runtime operations](../tests/verification/array.vf),
  [construction](../tests/verification/construction.vf) and selected
  [array algorithms](../tests/verification/operations.vf). The byte sort proof bounds the bucket index,
  counter increments and output writes. The [byte
  client](../tests/verification/client.vf) checks any finite sequence
  of appends, inserts, removals, pops, reserves, shrinks, reads and
  appends from a slice. For the last operation the client copies the
  byte and drops the view before the array can grow. While the slice
  has half the permission to the array, the client can read the original
  buffer but cannot resize it. A search callback
  can read the original array while the search holds it. The
  [padding proof](../tests/verification/padded-client.vf) tracks which
  bytes belong to initialized fields. It checks access to text pointers
  and lengths, moving values through storage and retiring a popped slot.
  The caller must take the value before the slot is reused. For a nonempty
  list of independently owned texts, `move_resize_drain` checks that the
  data pointer, length and owner of an arbitrary element survive a successful
  resize. It reads each field through a byte copy. It also checks that
  popping and releasing the elements returns the live allocation count to
  the value before the texts were allocated.
  The [text sequence](../tests/verification/text-edits.vf) can start at
  zero capacity. It covers pushes, pops including an empty pop, in-bounds
  reads, insertions, removals, reserves and shrinking. Each incoming text owns a separate
  buffer or represents an empty value. The proof tracks ownership through
  overlapping shifts, releases removed values and frees the final storage.
  `compare_resized_texts` compares every field with a typed snapshot taken
  before resize. `prepare_walk` transfers ownership to a fresh typed copy
  and proves the same [input contract](../tests/verification/text-list.vf)
  that the consuming loop requires. These copies run in the proof client.
  The [shared sequence](../tests/verification/shared-edits.vf) also covers
  repeated references. The [view proof](../tests/verification/shared-view.vf)
  checks the descriptor. Reading the payload needs separate permission.
- `verify-text` checks [text storage](../tests/verification/text.vf),
  nested arrays, callbacks, selected ownership rewrites and the
  [release of shared buffers](../tests/verification/mixed.vf).
  The text reader proofs check cursor progress and slice bounds for
  words, lines and split fields. Byte searches limit pointer differences
  to a signed 32-bit span. The append proof includes the one-byte path
  for a uniquely owned buffer with spare space.
  The release proof counts each owner's references in the remaining
  slots and outside the array. Only the last reference frees the buffer.
  The shared-list client derives room for the reference increments from
  the two lists' storage sizes. The [text client](../tests/verification/text-client.vf)
  also checks appending a range borrowed from the same text and releasing
  an item after any number of retains below the counter limit. It checks
  the success and allocation failure paths of `Text_try_with_length`.
  The [literal proof](../tests/verification/literal.vf) follows a nonempty
  list of unescaped words in [consume.hl](../tests/verification/consume.hl) through borrowing,
  cloning and the move into `walk`. It models the first allocation with
  a typed allocation of the same size and requires a null old pointer.
  The [copy proof](../tests/verification/padded-client.vf) compares two
  typed writes with the byte copy for a pair of elements. It checks the
  data pointer, length and owner separately from padding.
- `verify-compiler` checks selected compiler routines against contracts
  in the [compiler proofs](../tests/verification/compiler.vf). It uses
  the generated compiler source. Its scope is limited to the routines
  selected by the [proof generator](../tests/verification/array.hl).
  The [inference proof](../tests/verification/inference.vf) checks that
  clearing a conditional binding reduces the outstanding borrow count
  and requests another pass. A move from a heap field leaves the owner's
  access mode unchanged.
- The [direct call proof](../tests/verification/direct.vf) checks argument
  passing and cleanup given the receiver's stability. It rejects borrowing
  a consumed receiver or passing the wrong local. The stability decision
  itself is tested separately.
- The [text proof](../tests/verification/text.vf) checks input and buffer
  bounds for quoted output. The [comparison proof](../tests/verification/output/comparison.vf)
  checks that equality and ordering return zero exactly for equal bytes.
- `verify-output` checks generated programs and parts of the checker itself.
  The [cases](../tests/verification/output/checker/cases.hl) include
  byte pop, parent methods, nested loops, records with destructors,
  callbacks, text copies and combinations of these operations.
  The [dictionary update proof](../tests/verification/output/map-put.vf)
  distinguishes borrowed text keys from owned keys. An insertion needs
  an owned key. Updating an existing entry leaves a borrowed key with
  the caller and releases the previous value when required.
  For numeric updates with a saved lookup, the proof assumes the slot
  still belongs to the same key or the lookup missed. Integration tests
  cover the compiler's choice to reuse a lookup.
  The [record proof](../tests/verification/output/record.vf) checks copying
  and releasing the record in `examples/memory/clone_drop.hl`. It counts
  the clone and drop calls and assumes the two print hooks only read
  the text. The [nested byte copy](../tests/verification/output/byte-rows.vf) checks
  both copy loops under contracts for allocation and append. Each append
  to the outer list takes ownership of a copied row. The checker runs
  the proof generator on the consuming caller and on the [byte algorithms](../tests/verification/operations.hl).
  It recognizes subsets by their signatures and loop shapes.
  It maps parameter and local names to the
  proof templates and rejects ambiguous names. Repeated implementations
  of an operation must match after renaming. The [numeric printer proof](../tests/verification/output/numeric.vf)
  checks reads from byte and signed 64-bit lists.
  The [field return proof](../tests/verification/output/field-return.vf)
  checks a single text field. The getter clears the field before releasing
  the record and returns the original text. Mutation requires an owner.
  The [scalar checks](../tests/verification/output/checker/scalar.hl)
  handle a separate subset of integer and Boolean programs.

## Check the driver

After building the checker, run the focused driver checks from the repository root.

```sh
far --on mac-arm64 tests/verification/output/checker/target/checker verify-helpers
```

This runs the [driver helper tests](../tests/verification/output/checker/cases.hl)
that are also part of `verify-output`. The tests select functions from the
generated driver. They check dictionary operations, nested list cleanup,
record and collection copies, sorting callbacks, task results and generated
readers and writers. They check worker arguments and cleanup against the
task descriptors. The worker checks assume the native task runtime follows
its contracts.

The [capture proof](../tests/verification/output/capture.vf) follows the
command output and error text through a failed launch, a nonzero exit and
a successful return. The [byte loop](../tests/verification/output/byte-fold.vf)
checks the computed value against a calculation over the input bytes.

The [length writer](../tests/verification/output/store.vf) writes eight
bytes, least significant first. The [reader](../tests/verification/output/frame.vf)
proves that decoding those bytes gives the original nonnegative signed
64-bit length. It bounds a successful frame by the bytes left in the file.
The [text reader](../tests/verification/output/frame-text.vf) checks the
slice and releases it after conversion. The [archive reader](../tests/verification/output/archive.vf),
[encoder](../tests/verification/output/archive-encode.vf) and
[save function](../tests/verification/output/archive-save.vf) use contracts
for nested calls, storage and file operations.

For a whole-driver check, run the following command. It stops at the first
unsupported function or failed proof. The focused run does not issue a
whole-driver certificate.

```sh
far --on mac-arm64 tests/verification/output/checker/target/checker ownership driver
```

## Check a native build

After `verify-output`, run the checker from the repository root.

```sh
far --on mac-arm64 tests/verification/output/checker/target/checker build tests/verification/consume.hl
```

The checker verifies the generated source and asks the selected driver
to build in a fresh folder with `-O0 -g0 -fno-lto`. It checks the source, empty program
header, runtime headers and archive. It prints the build folder and saves
the proof certificate, native compiler version, replay arguments and hashes
of the driver and executable beside that folder with a `.json` suffix.
Keep that file as the original record.
Use the printed folder in place of `BUILD_FOLDER`.

```sh
far --on mac-arm64 tests/verification/output/checker/target/checker check-build BUILD_FOLDER
```

Both commands compile and link the checked source in a second folder
using a fixed argument list and compare the entire executable by digest.
On macOS checked builds use `-Wl,-reproducible` to avoid a different build
identifier at each link. The replay uses the current runtime and requires
the recorded compiler version and arguments. The check relies on the driver, native compiler,
linker and the integrity of the record. It accepts a single translation
unit with the standard runtime. Additional object files and generated
headers need separate contracts.

## How the output checker works

The checker reads the compiler's output and the Clang syntax tree.
The [tree proof](../tests/verification/output/tree.vf) checks that the
children come before their parent and that each node belongs to one
subtree at each level. The proof client calls the structure check and
reference collector together. For an accepted subtree, each reference to
a local or parameter occurs once in the collected list. The checker
compares references with declarations
by identity, name, kind and type. It also checks ranges, macro arguments
and the order of references within each call.
The [location proofs](../tests/verification/output/locations.vf) cover the
decision to omit a declaration, the bounds of child nodes, implicit child
positions and the order and bounds of macro arguments. They assume the
reader supplied the correct fields from Clang.

The [ownership analysis](../tests/verification/output/checker/analysis.hl)
records what happens to each value. A separate pass predicts the events
from the syntax tree. Reading a borrowed value also reads the owners it
depends on. The checker compares the history of each variable and the
order across variables. On a loop exit it checks local values and verifies
that outer values keep their earlier history and add only reads.
The [loop proof](../tests/verification/output/loop.vf) allows a checked
return or error after any finite sequence of read-only iterations. It
requires a valid read on the normal path and a balanced history for the exit.
The checker starts both branches from the same state. At a join it checks
the paths that continue. It recognizes reads and selected matching releases,
including a move followed by clearing the source.

The [transfer proof](../tests/verification/output/transfers.vf) calls the
ownership checker on each history in a finite chain. Each move must have
a receiving owner. An accepted chain has one final release. This proof
assumes the histories describe the same value. Connecting every generated
call to the correct history is a separate step.

The [format check](../tests/verification/output/format.vf) compares text,
signed integer and unsigned integer placeholders with their argument types.
A doubled percent sign consumes no argument. The [heap proof](../tests/verification/output/heap.vf)
covers a single integer field, a strong owner and a weak reference. It
models access while the owner is alive and cleanup after the last release.
It relies on allocation and payload copy contracts.

A certificate records the source digest, runtime profile, functions,
operations, ownership events, exits and individual function proofs.
The checker recomputes the evidence when given a certificate. An
unsupported expression or a mismatch stops the check. Either can also
occur for a safe program.

## Proof boundaries

The [copy model](../tests/verification/text-resize.vf) allocates, copies
live words and frees the old allocation. The [direct storage proof](../tests/verification/direct-storage.vf)
uses the runtime resize body. Its allocator contract preserves the common
byte prefix and the types of complete fields. It requires aligned storage
on success and an intact old allocation on failure. For a nonempty array
and any nonempty series of successful resizes, the proof compares direct
field reads with a byte copy. It uses the returned allocation for both
the borrowed and consuming loops. The [shared case](../tests/verification/shared-walk.vf)
tracks repeated and outside references and requires room for a retain.

The [list constructor](../tests/verification/padded-ops.vf)
requires typed source fields. Its copy contract preserves complete field
types in fresh storage. The empty case allows zero capacity and allocated
spare space. It checks both generated loops and final cleanup without
requiring an element read or an aligned data pointer for an empty list.

The driver record check matches 136 cleanup contracts, including 33 tagged
releases and 2 socket hooks. Clang checks tag values, field types, alignment
and offsets on the host. The checker matches anonymous fields to their
declarations and guards. VeriFast uses named union members and abstract
resources for release, retain and copy. Socket proofs model counters on
one thread. Native allocation, file descriptors and channels rely on contracts.

The checker reads guarded programs one declaration at a time from a single
Clang dump. It checks prototypes, task arguments, element widths and selected
conversions. The [Hilen dictionary lookup proof](../tests/verification/output/map-position.vf)
checks that the row is absent or in bounds before forming a pair pointer.
The checker matches the generated lookup and slot functions for text,
signed 64-bit integers and records with those fields. This proof and
the [native lookup proof](../tests/verification/output/map-find.vf)
use the [index construction proof](../tests/verification/output/map-index.vf)
to bound slot writes and reads when reusing or growing an index. It assumes
valid cached entries, callbacks that preserve keys and enough address space
for the allocation. For an indexed table of `n` entries the model requires
`16 * n + 64 <= SIZE_MAX`. It does not prove that probing terminates.
The [printer](../tests/verification/output/map-print.vf) assumes that the
order array contains valid positions. The
[update proof](../tests/verification/output/map-put.vf) checks replacement
and insertion under contracts for lookup, append and field cleanup.

The Hilen generators insert annotations into selected generated functions.
Some expressions need a different spelling for VeriFast. For the checked
text loops the checker compares Clang's unoptimized instructions for the
full program before and after replacing each element load with a copy of
`sizeof(Text)` bytes. The storage proof checks the bounds of this copy
and decodes the fields separately. The comparison applies to the host
compiler and target. The callback proof
also checks the positional initializer and explicit Boolean conversion.
It verifies both orders of the two calls in the initializer separately.

The proofs depend on the compiler front end, data layouts, allocator,
byte copies, failure handlers and the [listed helper contracts](../tests/verification/output/checker/contracts.hl).
The padding proof needs valid field types at the destination. Alignment
requires an aligned base, stride and field offset. Single-thread proofs
model atomic counters as ordinary fields and require room for increments.
Checking selected source files does not establish that the same code
and flags produced every linked object.
