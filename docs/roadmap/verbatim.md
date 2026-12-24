# Verbatim Rust ports

Verbatim is an agent-assisted port into ordinary Hilen. Keep the original application
available as the reference. The agent reads each implementation and expresses the
same solution in Hilen. The resulting package builds independently of the porting
process.

## What must survive

Keep relative folders, file stems, entry points, module boundaries, responsibility
for state and cleanup, algorithms, public behavior and data formats. Keep names
where Hilen permits. Keep inline tests beside the implementation and separate tests
at their original paths. A helper may use a named record in place of a tuple, a
loop in place of an iterator chain or a template in place of a trait. Keep control
flow, evaluation order, early exits and errors observable in the same circumstances.
Record any change in ownership, copying, ordering, concurrency or public interfaces.

Pin the source revision, target platforms, features and dependency versions. List
source and test paths, declarations, targets, assets, generated inputs, migrations
and external services. Match each item to its destination. Include conditional
items and calls hidden behind macros. Compare discovered tests per target with the
source list. Keep the original fixtures, inputs, assertions and expected failures.
Never merge several original tests into one or count an ignored test as a pass.

Port a dependency and its tests together before changing callers. Identify a gap
as an ordinary adaptation, missing library operation, compiler defect or language
limitation. First prove it with the smallest relevant test. Put reusable fixes in
the owning library or compiler. A pending gap stays visible in the comparison.

Run corresponding tests with the original and new builds. Compare outputs on the
same disposable inputs, including malformed data, cancellation and restart.
For interfaces, compare real reference frames and input sequences. Compare build
time, elapsed time, memory and allocation behavior under matching conditions.
Keep unresolved and untested items explicit. A port does not authorize migration
of live data or replacing a running service.

## First reference

The desktop app takes priority over [wire performance work](performance.md#banda-wire-performance).
Keep the wire implementation and comparison tools available during the app port.

Use the Rust Banda wire package as a trial. Check the source inventory again at
the chosen revision. The initial reference at `34e0f39` has 24 Rust files under
`wire/src`, 57 test declarations and 203 assertion sites. The Hilen Banda
`wire/fixtures/rust.txt` contains 115 lines. Regenerate or check the fixtures
against the chosen Rust build before relying on them. Test both directions.
Include malformed frames, empty slices, command ranking ties, unknown variants,
omitted fields, attachment paths and every original checklist assertion.

## Compiler and library support

The [desktop port](https://github.com/hilen/banda/tree/main/verbatim) uses
the [package rules](../packages.md), [ownership checks](../ownership.md),
[trailing closures](../../tests/integration/trailing_closures.hl) and
[events](../../tests/integration/events.hl). These sections describe design
targets. Check availability and limits in the selected compiler and consumer.

### Source layout and targets

- Explicit file namespaces can span files and nest. All declarations are public
  within the package. Keep `export.hl` for external visibility. Plain imports
  expose all names. Resolve ambiguous uses by qualification. Support file-local
  aliases, selective imports and aliases of selected names.
- A manifest's `[targets]` maps names to entry files. Keep shared sources and
  select only the requested entry point. Preserve single-target project behavior.
  No implicit executable discovery by folder.
- Define feature defaults in `[features]`. Allow a command-line feature selection
  and conditional dependencies by feature, operating system or test mode.
  Exclude inactive dependencies before resolving or fetching them. Include the
  effective configuration and target in cache identity.
- Use bracket attributes before declarations and statements. Allow conditional
  groups without a new scope, chained alternatives and a final fallback. Select
  before type checking. Support `os`, `arch`, `feature`, `test` and negation.
  Values for a key are alternatives. Separate conditions must all hold.

### Compile-time properties and serialization

- Keep field and case attributes at the end, after any default. Put attributes
  above types and functions. Use commas between keys and spaces between values,
  as in `[os: linux macos, arch: arm64 x64]`. A flag has value true.
- Expose typed heterogeneous compile-time properties on fields, cases, structures
  and enums through reflection. Preserve repeated test cases. Distinguish indexing
  from attribute lists. Diagnose unsupported values and conflicting rules.
- Share encoding and decoding rules across formats. Support field names, aliases,
  ordinary defaults, skipping in either direction, skipping empty values,
  flattening, variant tags, case conversion and unknown variants. Specialize
  traversal for the type and format. Keep format-specific input and output in
  the format library. Allow custom representations.

### Ownership, comparisons and concurrency

- `Borrow<T>` denotes read-only access. Infer its owners, including for fields,
  optionals, collections and returned views. Protect every possible owner through
  the last use. Reject dangling references. A clone produces an owned value.
- `Shared<T>` supports several owners and weak references. Define mutation,
  thread transfer, cycle behavior and final release before enabling new access.
  Check mutable accesses from iteration and lookup for exclusivity and escape.
- Compare arrays and slices in order, sets and dictionaries independent of order,
  fields recursively and active enum payloads by value. Honor custom equality.
  Reject unsupported comparisons and preserve both operands.
- A `select` block waits for several operations, fairly chooses one ready branch
  and cancels pending waits. Preserve messages on unselected channels. Check
  early returns, errors and cancellation with one worker and simultaneous events.

### Tests

Support test-only declarations, imports and helpers, qualified test names,
async tests, timeout in seconds, repeated case attributes, expected returned
errors and ignored tests with reasons. A crash or timeout cannot satisfy
`expect_error`. Preserve disabled tests in discovery and offer a way to run them.
Use explicit helpers for setup and cleanup.

### Collections and iteration

- Add in-place retention, draining all items, ranges or matches, clearing,
  capacity controls, truncation, resizing, adjacent deduplication and stable
  unique values. Support reverse, swap, rotate, fill, slice copy, splice,
  checked splits, binary search, sortedness checks, deques and ordered maps
  and sets.
- Support safe array access, mutable lookups, first and last mutable items,
  dictionary values, and default indexing with lazy insertion. Return removed
  array elements, optional removed dictionary values and optional replaced
  dictionary values. Keep set removal boolean.
- Keep ordinary eager operations. Add explicit lazy, mutable and consuming
  iteration, indexed and key-value loops, zip, chain, overlapping windows,
  chunks, grouping adjacent items, flatten, flat map, filter map, find map,
  map while, take and skip by count or condition, next, next back, nth, peek,
  step and reverse. Preserve short circuiting and borrowed storage.
- Support index search by condition, last match and last matching index,
  stable key sorting with one key evaluation per element, in-place sorting,
  partition into matched and unmatched groups, minimum and maximum by value
  or key, sums and conditional counting.

### Text, optional values and numbers

- Split once from either end into borrowed before and after fields. Support
  prefix and suffix removal, trimming ends or selected characters, byte offset
  searches, limited replacement, lazy text iteration and repetition.
- Cover truncation by byte and character, reverse and limited splitting, matches
  and offsets, character boundaries, ASCII operations, case-insensitive
  comparison, lossy decoding, insertion, removal and range replacement.
- Cover optional and result mapping, error mapping, chaining, lazy fallbacks,
  conditional checks, filtering, combining, flattening, transposing, conversion,
  taking, replacing and obtaining or inserting values.
- Cover checked, saturating and wrapping arithmetic, byte order and integer
  division helpers. Specify invalid inputs and boundary behavior per operation.

## Verification impact

Read [verification](../verification.md) and [array safety](array-safety.md).
Preserve the current runtime layouts and ownership evidence for existing programs.
Check generated code as well as the Hilen surface. Keep rejected cases that expose
unsafe changes. Never accept an unsupported operation by omitting it from a proof.

- Namespaces, attributes and targets affect declaration identity, generated names,
  record layouts and which code is checked. Check duplicate names, imports,
  caches, generated headers and cleanup contracts.
- Returning a borrow must keep its source live through callers. Mutable iteration
  and lookup must exclude invalidating changes. Shared ownership needs separate
  reasoning about final release, including cross-thread access if allowed.
- Moving an element out of a collection transfers its cleanup obligation. Check
  overlapping shifts, errors, empty arrays and repeated owners. Dictionary
  updates must account for both key ownership and the previous value.
- Lazy readers must advance or stop within the input. Check early exits,
  callbacks, text boundaries and the lifetime of every yielded view.
- Record focused test and proof results separately. Existing verification
  covers selected routines and examples. A successful focused run cannot
  certify the entire driver or an application.
