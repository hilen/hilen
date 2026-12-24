# Performance

Measure the same Hilen programs before and after each compiler change.
Use the [language comparison](../../benchmarks/README.md) to find slow
operations. Use [paired runs](../../benchmarks/compare.py) to measure the
effect on unchanged source. Record the input, median, spread, peak memory
and how many pairs improved. Report slower results too.

For compiler changes, measure only Hilen. Reuse the other languages from
a saved run with matching inputs on the same builder. Show which results
were reused. Use `--report` for saved tables and `--all-languages` only
when a fresh comparison of all languages is requested.

## Current implementation

- [Text loops](../../compiler/emit_blocks.hl) walk words, lines, split
  fields and bytes directly. A read-only loop borrows each item while
  the input stays alive. Read-only loops also borrow array elements.
  A saved collection still has its own array.
- [Method calls](../../compiler/emit_values.hl) can borrow a record from
  a changing method for a read-only call when the other arguments are
  simple reads or literals and the callee takes no ownership.
- [Text equality](../../std/values.h) checks lengths before comparing bytes.
  Ordering still compares the common prefix. Quoted output collects up to
  256 bytes before writing. [Array appends](../../std/array.h) check for
  spare capacity before handling slices and growth.
- [Dictionaries](../../compiler/emit_dictionaries.hl) mix the bits of text
  hashes before selecting a slot. Assignment with a cloned text key copies
  the key only on insertion. Numeric updates can reuse a lookup of the
  same dictionary and text key across simple arithmetic. Records with
  default equality and text, integer or boolean fields can use the index.
  This includes declaration names and compound type keys.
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

On m5 Linux Arm64, the 300,000-word test takes 5.84 ms. The full
1,000,000-word test takes 16.75 ms. Both are medians of ten runs after
two warmups, including process startup.

For [self-compilation](../self-hosting.md#measure-self-compilation),
the release compiler generates C in 1.48 seconds. The complete default
driver build takes 29.99 seconds with GCC 16.2 at `-O1`. The same
source with the [reference compiler](https://github.com/hilen/hilen/commit/c60d9ab1b8c86524346800b6f3dd1f888f373caa)
takes 2.63 and 33.24 seconds respectively. The medians cover six pairs
for C generation and four for complete builds after one warmup each.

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
