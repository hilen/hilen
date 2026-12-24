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

## Banda wire performance

Defer optimization while porting the desktop app. Keep the
[Verbatim comparison](verbatim.md#first-reference) reproducible. These are
release command-line measurements on Linux Arm64 on m5-linux. They include
startup, file input and output. They do not measure app responsiveness,
network time or compiler speed.

### Baseline

The reference is Rust Banda at `34e0f397f549fc127fba3f7fac203e752dbe0472`.
The [port and comparison programs](https://github.com/hilen/banda/tree/main/verbatim)
live under `dev/apps/banda/verbatim`. The reference Hilen driver includes
the wire format changes over `9fbce09`. Its binary digest is
`e17ffaff839e49ce6f64885bd84720e63bafecd60f446b0f85cf52aef377bf58`.
Record a new baseline if the source, dependencies, compiler or machine changes.

- **Wire round trips, 122,000 lines.** Rust took 76.25 ms and Hilen took
  228.53 ms, or 3.00 times as long. Median peak memory was 15,288 KiB and
  28,506 KiB respectively. Rust made 763,011 allocation calls requesting
  126,095,644 bytes. Hilen made 9,312,013 calls requesting 426,004,577 bytes.
- **Mixed operations, 11,000 lines.** Rust took 21.47 ms and Hilen took
  40.96 ms, or 1.91 times as long. Median peak memory was 8,768 KiB and
  16,544 KiB respectively. Rust made 301,011 allocation calls requesting
  961,828,644 bytes. Hilen made 1,474,012 calls requesting 1,057,879,361 bytes.
  One Rust run took 47.79 ms. Keep individual timings with the medians.

### Reproduce the comparison

Use `far` from m1. Keep the reference and the port on the same builder.
Build the locked Rust wire package with `compare/tools/compare.rs` as its
release example. Build `wire/matcher` with the locked release dependencies,
put its directory on `PKG_CONFIG_PATH`, prepare the selected compiler's crypto
inputs and build the Hilen `compare` project in release mode. Keep the same
native fuzzy matcher in both runs. Record build flags, versions and cache state.

Both programs read a file named `input` in their working directory.
For the first workload, concatenate the 115 regenerated Rust fixtures matching
`banda/wire/fixtures/rust.txt` and the seven lines in `compare/extra.txt`.
Include all four flattened login requests, explicit nulls, omitted fields and
the binary frame. The 122-line round trip output has SHA-256
`63064f02053a070e9c0a9a0aafc6b8fd3bb3f1a107f47a966d375d32faec731a`.
For the second workload use `compare/mixed.txt`. It covers eight command
queries over fourteen names, checklists, tick removal and image names.
Repeat each complete input 1,000 times in a separate file. Compare the full
outputs byte for byte before timing.

Use `compare/tools/measure.c` for elapsed time and process peak resident
memory. Run four groups in Rust, Hilen, Hilen, Rust order. Start a fresh
process each time and redirect its output to the null device. Report all
eight samples per language and their medians. Run `compare/tools/alloc.c`
separately. It counts successful malloc, calloc and realloc requests,
including the full requested size on resize. Totals include runtime and
test harness allocations. They exclude direct mappings and do not measure
live heap size. Keep separate timing and allocation logs for both workloads.

### Investigation after the app port

Profile the unchanged programs first. Capture processor samples and allocation
stacks. Separate file handling, decoding, encoding, frame handling, matcher
setup, command ranking and reply parsing. Keep the complete workload alongside
isolated tests. The following differences are leads. Their costs are unmeasured.

- Hilen collects input lines before processing them. Rust walks the input
  string. Compare lazy line reads and an in-memory run to separate test
  harness cost from wire code.
- Check field lookup, aliases, flattened tags, escaped text, temporary buffers
  and repeated scans of nested records. Compare ordinary and annotated records.
- Inspect generated ownership operations for retained titles, optional fields,
  search results and frame slices. Measure temporary arrays in menu traversal
  and reply parsing. Check whether borrowing enum payloads or truncating arrays
  of borrowed text can remove a copy without extending a borrow unsafely.
- Measure matcher creation separately from scoring and sorting. Preserve
  ranking ties, Unicode behavior and the original dependency during comparisons.

Change one measured cause at a time. Compare elapsed time, memory, allocation
calls and requested bytes against both the unchanged port and Rust. Report
tradeoffs. Repeat all 57 original tests, ten consumer tests, bidirectional
fixtures and malformed inputs. Rerun affected ownership tests and proofs for
compiler or runtime changes. Measure the real app separately before attributing
any visible delay to wire processing.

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
