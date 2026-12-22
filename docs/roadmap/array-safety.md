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

The storage proofs allow padding between fields. They cover moving an
element into an array, taking the last element out and making its slot
available again. The text proofs also cover repeated owners in any order
and references held outside an array. The proofs use a single thread.

## Next steps

1. **Connect the caller to storage.** Start at the text list in
   [consume.hl](../../tests/verification/consume.hl). Carry the layout,
   initialized fields and ownership of each value through construction,
   a loop read and release. Prove the field types and alignment after
   allocation and resize. Check that the pointer to a field belongs to
   the same allocation. Keep padding separate from field values.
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
5. **Measure coverage.** Extend the checker to nested byte array copies
   and the search and sorting operations. Run it on larger programs and
   the compiler itself. Record unsupported constructs, false rejections,
   added rules and the time for fresh and unchanged builds.
6. **Check the whole build.** Include all headers, flags, generated
   helpers, templates, native objects, cached files, mobile entry points
   and the linker. Tie the evidence to the exact executable. Decide when
   a build must fail if there is no proof.

Prove concurrent access and the last release across threads separately.
Extend the rules to dictionaries, sets and heaps only when their contracts
are clear. Source behavior, leak freedom and the safety of every program
accepted by the language each need their own argument.
