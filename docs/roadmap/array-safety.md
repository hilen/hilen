# Array memory safety

The goal is to prove that every legal sequence of operations on an
`Array<T>` is memory safe. The length of the sequence is unrestricted.
Each element type must say how to read, copy, move and release a value.
Start with a byte and an owning [Text](../../std/text.h). Keep the same
[Array layout](../../std/array.h) in generated code and the runtime.

## What works

The [verification guide](../verification.md) describes the proofs and how
to run them. The runtime proofs cover individual operations under explicit
conditions. The experimental checker reads generated code independently
of the compiler's ownership decisions. It can reject a safe program when
it does not recognize an operation.

The checker verifies rules for syntax trees, argument positions, declaration
identity, reads through views and the order of ownership changes. Its loop
proof allows any finite sequence of checked paths that only read outer
values. Separate proofs cover selected generated functions, including
byte pop, loops over text and a callback that prints and drops a record.

The [text proofs](../../tests/verification/text.vf) check that word,
line and split readers advance or stop and return ranges inside their
input. The [byte sort proof](../../tests/verification/operations.vf)
tracks the total across all 256 counters and bounds each write.
Extend the output checker to follow borrowed items through nested
text loops, early returns and calls that keep an item.

The storage proofs allow padding between fields. They cover moving an
element into an array, taking the last element out and making its slot
available again. The text proofs also cover repeated owners in any order
and references held outside an array. The proofs use a single thread.

The [byte client](../../tests/verification/client.vf) and [text client](../../tests/verification/padded-client.vf)
check arbitrary finite sequences of the operations listed in the
[verification guide](../verification.md). The independent and
[shared](../../tests/verification/shared-edits.vf) text sequences cover
empty arrays, growth, shifts, removal and final cleanup. The shared
sequence accounts for repeated references and external owners.

The [literal caller](../../tests/verification/literal.vf) follows the
two words in `consume.hl` through the two readers and the consuming call.
The [storage client](../../tests/verification/padded-client.vf) compares
the typed writes with the copied bytes. Its `move_resize_drain` proof
starts with any positive number of independently owned texts. It moves
them into an array, resizes the storage, checks the same index before
and after, then pops and drops every value. It reads fields by copying
their bytes into typed locals.

## Coverage

The ownership checker accepts 19 of the 39 programs under
`examples/basics` and `examples/memory`. These include mixed integer and
text ownership in `variables.hl`, error returns in `early_return.hl`,
dictionary iteration in `iteration.hl` and weak references in `heap_weak.hl`.
A safe program can fail when the checker lacks a rule. This count measures
example coverage only.

The driver passes the header and record checks. The record check matches
136 cleanup contracts. The checker reads the driver's declarations in
parts and checks tagged field bindings, socket hooks and task captures.
The [focused checks](../verification.md#check-the-driver) cover 254 driver
helpers and 32 worker and cleanup functions. They include dictionary
operations, task callbacks and library archive handling.
The whole-driver check stops at `Project_value_add_portable_c_2`.

On m5, median times in seconds for three fresh checked builds and three
separate rechecks are 0.446 and 0.363 for `owned.hl`, 1.585 and 1.485 for
`consume.hl`, and 1.020 and 0.937 for `operations.hl`. Each command uses
the native verifier, a prepared driver and runtime, and all three layouts.
The times exclude builder startup and synchronization. Other builds can
run on the same machine.

## Next steps

1. **Extend direct reads.** The [direct storage proof](../../tests/verification/direct-storage.vf)
   checks generated loops and cleanup after repeated resizes under a
   typed allocator contract. It covers empty lists and selected constructors.
   Establish the initial field types at the remaining construction sites
   and extend direct reads to nested containers.
2. **Connect the checker rules.** Prove that the reader gives the checked
   tree and source ranges to the analysis. Cover skipped headers, macros,
   implicit conversions and expressions that do not run. Derive each
   helper's effect from its definition or list its exact contract. Show
   that every accepted call satisfies the callee's conditions.
3. **Cover every exit.** Link the branch and loop checks to all paths
   through the function. Prove that the array and its count stay valid
   between the loop test and the read. Cover nested loops, partial moves,
   error returns, callbacks and cleanup during argument evaluation.
4. **Finish the runtime contracts.** Check overlapping inputs, allocation
   failure, callbacks that call back into the array and reference count
   limits. Show when a slice prevents a buffer from moving. Prove that
   the last release runs each required destructor exactly once.
5. **Check the whole driver.** Match anonymous unions to their active tags,
   declarations to definitions and native calls to contracts. Read the
   syntax tree in parts while checking every source range and declaration
   identity. Start with the [portable source helper](../../driver/archive.hl).
   It borrows a project and a path while changing the generated program.
   Check its dictionary reads, file errors and cleanup on every exit.
6. **Check the whole build.** Include all headers, flags, generated
   helpers, templates, native objects, cached files, mobile entry points
   and the linker. Tie the evidence to the exact executable. Decide when
   a build must fail if there is no proof.

Prove concurrent access and the last release across threads separately.
Prove dictionary probe termination and the validity of the order array
used for printing. Extend heap checks to records with owned fields and
define the ownership rules for sets. Source behavior, leak freedom and
the safety of every program accepted by the language each need their
own argument.
