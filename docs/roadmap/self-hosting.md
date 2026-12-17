# Building Hilen with Hilen

The [compiler](../../compiler/hilen.toml) checks Hilen and generates C.
The [standalone driver](../../standalone/hilen.toml) reads projects,
invokes the system C compiler and runs tests.

## Build on macOS

Run `make standalone` from the repository root. The [Makefile](../../Makefile)
builds the seed compiler from the C files and headers in
[compiler.tar.gz](../../bootstrap/compiler.tar.gz). The seed builds
the current compiler. That compiler builds the next one, which repeats
the build in a separate directory.

The final two builds must produce the same file names and identical bytes
for every C file and header. Each build has a separate home folder.
Its search path contains only `cc`, `as`, `ld` and `cat`.
The verified executable is `target/self-host/hl`.

## Tests

Run `make test-standalone` to build the compiler, build the native
network library and run the Hilen packages. Set `OPENSSL_PREFIX`
to the OpenSSL installation if it differs from
`/opt/homebrew/opt/openssl@3`.

The test runner sets `HILEN_TEST_COMPILER` to the verified executable.
The [self-compilation test](../../tests/self_host/main.hl) repeats the
build in an isolated folder and compares generated files.
For a separate comparison of deterministic programs, the
[integration runner](../../tests/integration/runner.hl) accepts a
different compiler through `HILEN_COMPARE_RUNTIME`.

## Binary files

The byte functions live alongside the text functions in [file.hl](../../std/file.hl).

```hilen
read_bytes(path: Text) -> Result<[U8]>
write_bytes(path: Text, bytes: [U8]) -> Result
append_bytes(path: Text, bytes: [U8]) -> Result
```

Reuse the file operations in [file.c](../../std/file.c). Read into a
mutable byte array. A write replaces the contents. An append keeps them.
Check each operation with `?`. Preserve every byte, including zeros, so
the compiler can read and write object code in `.hllib` files.

Expose the UTF-8 bytes of a text through `text.bytes`. Convert back with
`Text.from_bytes(bytes)?`. Return an error for invalid UTF-8.
Test empty files, all 256 byte values, overwrites, appends and file errors.

## Sets

Use the same hashing, equality and key restrictions as `Dictionary`.
Create an empty set with `Set<Text>()` or remove duplicates from an array
with `names.set`. Support iteration with `for name in names`.

```hilen
Set<T> {
    insert(value: T) -> Bool
    remove(value: T) -> Bool
    contains(value: T) -> Bool
    count -> I64
    is_empty -> Bool
    clear
    values -> [T]
    union(other: Set<T>) -> Set<T>
    intersection(other: Set<T>) -> Set<T>
    difference(other: Set<T>) -> Set<T>
}
```

`insert` and `remove` return true only when they change the set.

## Indices for declarations and types

Store declarations in arrays. Map each name to the index of its
declaration. Keep indices stable while the checker uses them. This lets
the checker refer to syntax nodes without storing borrows in structs.

Give each distinct compound type a stable index in a type table.
For example, an array type points to its element type and a dictionary
type points to a pair of key and value types. Use the type kind and index
in dictionary keys, as in [program.hl](../../compiler/program.hl). Keep the
existing dictionary key rules.

## Nested patterns

Allow a case inside another case in a match arm.

```hilen
value {
    Some(Circle(radius)) print(radius)
    _ {}
}
```

Bind `radius` only when both cases match. If either case fails, try the
next arm. Check that the arms cover every possible value, including
other shapes inside `Some`.

## Compile-time file embedding

```hilen
embed_text(path: Text) -> Text
embed_bytes(path: Text) -> [U8]
```

Use these built-ins to bundle the standard library with the compiler.
Require a string literal and resolve it relative to the source file that
contains the call. Allow both calls in constant declarations.

Report a missing or unreadable file at compile time. Reject invalid UTF-8
in `embed_text`. Both calls give the value directly. Track embedded files
as build inputs so a change to one rebuilds the code that embeds it.

## TOML

The typed functions follow [json.hl](../../std/json.hl). Struct fields
accept underscores or hyphens in keys. Both writers use hyphens.
The reader handles tables, arrays, strings, decimal numbers and booleans.
Dates, multiline strings and nondecimal integers remain to be implemented.

```hilen
from_toml Text -> Result<T>
toml T -> Text
pretty_toml T -> Text
```

Use the reader for `hilen.toml`, including build profiles. Keep the
source positions needed to point out errors in the manifest. Check that
both writers produce text that reads back into the same values.

## macOS object files

Use the Hilen reader for little-endian 64-bit Mach-O objects.
The [comparison test](../../tests/integration/frontend.hl) checks its output
against the names reported by `nm`.
Read the Mach-O symbol table of each input object file. Collect undefined
names in one set and global definitions in another. Subtract the definitions
after reading all files so one object can supply a name another needs.

Sort the remaining names and write the target's `.tbd` file. This gives
the linker a shorter list of system symbols to read. Keep the system list
as a fallback when an object cannot be read, including inputs that still
contain compiler intermediate code. Compare the symbol lists from both
compilers on the same objects.
