# Prove memory safety for Array

[Array](../../std/array.c) grows its buffer without checking for
size overflow or allocation failure. Indexing returns an address that
can become invalid when the buffer moves.

Prove that every sequence of calls that follows the rules below
is memory safe, regardless of its length.

## Proof steps

- Define a valid array. It owns a buffer large enough for its capacity
  with the right alignment, or uses empty storage at zero capacity.
  The count is between zero and capacity. Each element below the count
  is initialized and follows the ownership rules of its type.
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
  checks individual runs for undefined behavior, much like Miri for Rust.
  It supports a subset of C. Its external functions exclude `realloc`,
  which Array uses to resize its buffer.
