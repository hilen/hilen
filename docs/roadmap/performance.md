# Performance

Measure the same Hilen programs before and after each compiler change.
Use the [language comparison](../../benchmarks/README.md) to find slow
operations. Use [paired runs](../../benchmarks/compare.py) to measure the
effect on unchanged source. Record the input, median, spread, peak memory
and how many pairs improved. Report slower results too.

## Current implementation

- [Text loops](../../compiler/emit_blocks.hl) walk words, lines, split
  fields and bytes directly. A read-only loop borrows each item while
  the input stays alive. A saved collection still has its own array.
- [Dictionaries](../../compiler/emit_dictionaries.hl) mix the bits of text
  hashes before selecting a slot. Assignment with a cloned text key copies
  the key only on insertion.
- [Sorting](../../compiler/emit_lists.hl) uses the stable merge sort in
  the runtime for general values and custom comparisons. Natural byte
  order uses 256 counters. The compiler orders its own lists of source
  positions in place.
- [JSON](../../std/values.h) stores field names and array offsets until
  an error needs a readable path. The integer reader accumulates up to
  19 digits while scanning and checks wider values with 128-bit arithmetic.
- [Heap storage](../../std/memory.c) and [text buffers](../../std/text.c)
  reuse memory. Check programs that hold references across a change as
  well as programs that release each value immediately.

## Reference measurements

On m5 Linux Arm64, the paired 300,000-word test takes 9.45 ms with
7.64 MiB peak memory. The separate [source word counter](../../benchmarks/programs/words.hl)
takes 25.40 ms for 300 passes over `compiler/emit_values.hl`.
These are medians of ten runs with process startup included.

For [self-compilation](../self-hosting.md#measure-self-compilation),
the release compiler generates C in 2.68 seconds. The complete default
driver build takes 34.40 seconds with GCC 16.2 at `-O1`. The same
source with the [reference compiler](https://github.com/hilen/hilen/commit/544bdde5ced21f1b7b2dc7c6d54b9b341bf84b6b)
takes 3.21 and 35.55 seconds respectively. Each median covers five
runs after one warmup. The resulting compilers emit identical C.

## Next measurements

- Profile text dictionary lookups with short, long and repeated keys.
  Measure repeated searches during updates and the cost of retaining
  temporary text slices. Keep key equality, iteration order and evaluation
  order intact.
- Compare buffered byte output with per-byte writes. Measure the cost
  of foreign calls and the time spent in the operating system separately.
  Check short writes and errors.
- Measure array growth, copying and bounds checks in numerical loops,
  graph traversal and ordinary programs. Only remove a check when the
  compiler can prove the index is in range.
- Profile the compiler on itself and on a smaller application. Separate
  Hilen processing from native compilation and linking. Check how much
  work a single source edit repeats.

For each change, keep the [ownership proofs](../verification.md) and
negative tests current. Track memory as well as elapsed time. The
[verification roadmap](array-safety.md) lists the remaining proof work.
