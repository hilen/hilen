# Checking array and text memory safety

Hilen has an experimental [output checker](../tests/verification/output/checker/main.hl)
and separate proofs of runtime and compiler code. Regular builds do not
require these checks. A successful run covers the checked functions under
their stated conditions. The [roadmap](roadmap/array-safety.md) lists the
work needed to make a claim about a whole executable.

## Run the checks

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

- `verify-array` checks [runtime operations](../tests/verification/array.vf),
  [construction](../tests/verification/construction.vf) and selected
  [array algorithms](../tests/verification/operations.vf). The
  [padding proof](../tests/verification/padded-client.vf) tracks which
  bytes belong to initialized fields. It checks access to text pointers
  and lengths, moving values through storage and retiring a popped slot.
  The caller must take the value before the slot is reused.
- `verify-text` checks [text storage](../tests/verification/text.vf),
  nested arrays, callbacks, selected ownership rewrites and the
  [release of shared buffers](../tests/verification/mixed.vf).
  The release proof counts each owner's references in the remaining
  slots and outside the array. Only the last reference frees the buffer.
- `verify-compiler` checks selected compiler routines against contracts
  in the [compiler proofs](../tests/verification/compiler.vf). It uses
  the generated compiler source. Its scope is limited to the routines
  selected by the [proof generator](../tests/verification/array.hl).
- `verify-output` checks generated programs and parts of the checker itself.
  The [cases](../tests/verification/output/checker/cases.hl) include
  byte pop, parent methods, nested loops, records with destructors,
  callbacks, text copies and combinations of these operations.

## How the output checker works

The checker reads the compiler's output and the Clang syntax tree.
The [tree proof](../tests/verification/output/tree.vf) checks that the
children come before their parent and that each node belongs to one
subtree at each level. The checker compares references with declarations
by identity, name, kind and type. It also checks ranges, macro arguments
and the order of references within each call.

The [ownership analysis](../tests/verification/output/checker/analysis.hl)
records what happens to each value. A separate pass predicts the events
from the syntax tree. Reading a borrowed value also reads the owners it
depends on. The checker compares the history of each variable and the
order across variables. On a loop exit it checks local values and verifies
that outer values keep their earlier history and add only reads.

A certificate records the source digest, runtime profile, functions,
operations, ownership events, exits and individual function proofs.
The checker recomputes the evidence when given a certificate. An
unsupported expression or a mismatch stops the check. Either can also
occur for a safe program.

## Proof boundaries

The Hilen generators insert annotations into selected generated functions.
Some expressions need a different spelling for VeriFast. For text loop
reads the checker compares Clang's unoptimized instructions for the full
program before and after expanding the subscript. The callback proof
also checks the positional initializer and explicit Boolean conversion.
It verifies both orders of the two calls in the initializer separately.

The proofs depend on the compiler front end, data layouts, allocator,
byte copies, failure handlers and the [listed helper contracts](../tests/verification/output/checker/contracts.hl).
The padding proof needs valid field types at the destination. Alignment
requires an aligned base, stride and field offset. Single-thread proofs
model atomic counters as ordinary fields and require room for increments.
Checking selected source files does not establish that the same code
and flags produced every linked object.
