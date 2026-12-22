# Prove memory safety for Array

[Array](../../std/array.h) and [Text](../../std/text.h) each have one
representation shared by generated code and the standard library.
[Array growth](../../std/array.c) checks the allocation size and result.
A resize can invalidate an element address. A slice held by generated
code retains its owner. A borrowed view in the standard library relies
on the caller to keep storage alive and stable.

Prove that every sequence of calls that follows the rules below
is memory safe, regardless of its length.

## Proof steps

- Distinguish an owner from a [borrowed slice](../ownership.md#slices).
  An owner has aligned storage for its capacity and a count between zero
  and capacity. A nonempty slice has zero capacity and points to a range
  of initialized elements in a live owner. Dropping a slice releases
  neither the elements nor the buffer.
- In a consuming loop, prove that the loop takes each element once.
  On early exit, only the unvisited elements belong to the array.
- Prove that creation gives a valid array. Prove that each method
  accesses memory safely and leaves every live array valid. Cover size
  overflow and allocation failure. Prove that dropping an array releases
  its resources exactly once.
- Specify what callers and element callbacks must do. Check that the
  compiler enforces these rules. For example, a caller cannot keep using
  an element address after an append moves the buffer.
- Start with the [VeriFast array example](https://github.com/verifast/verifast/blob/master/examples/arraylist.c).
  Also evaluate the [Verified Software Toolchain](https://vst.cs.princeton.edu/).
  Record the assumptions and rerun the proofs whenever the implementation
  or its contracts change.

## Runtime checks and proofs

Runtime checks can find a failing sequence of calls. A proof must cover
every valid sequence.

- Evaluate [Frama-C](https://www.frama-c.com/) on the C23 array code.
  Check whether E-ACSL can test the same contracts at runtime that WP
  proves. Use Eva to look for possible overflow and invalid memory access.
- The [CompCert C interpreter](https://compcert.org/man/manual004.html)
  checks individual runs for undefined behavior.
  It supports a subset of C. Its external functions exclude `realloc`,
  which Array uses to resize its buffer.
