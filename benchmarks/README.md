# Benchmarks

Math against C, C++, Rust, Swift and Go on 5 tests of
[The Computer Language Benchmarks Game](https://benchmarksgame-team.pages.debian.net/benchmarksgame/).
Each test folder holds 1 program per language and `expected.txt`, the output
the site gives for the small size. The Rust programs are the bins of the cargo
project in `rust`.

## Run

`run.py` runs on a builder in 1 far job:

```sh
far 'cd benchmarks && ./run.py'
far 'cd benchmarks && ./run.py nbody fasta'
```

It builds every program, then runs each one at the small size and compares
its output with `expected.txt`. A wrong output stops it before any timing.
Then it runs each program 3 times at the official size, with its output sent
to `/dev/null`, and prints the best time, the CPU time of that run and the
load of the machine when the program started.

The builder needs clang, swiftc, go, cargo, uv and math. kotik has all of
them. Go comes from the `mac-runner` layer of `shell/data/packages.txt` in
thing.

## The tests

| test          | what it works on                     | small | official |
| ------------- | ------------------------------------ | ----- | -------- |
| binarytrees   | many small heap values made and freed | 10    | 21       |
| spectralnorm  | real numbers in arrays               | 100   | 5500     |
| nbody         | real numbers in an array of structs  | 1000  | 50000000 |
| fannkuchredux | whole numbers in small arrays        | 7     | 12       |
| fasta         | whole numbers and text output        | 1000  | 25000000 |

The site checks n-body with `ndiff -abserr 1.0e-8`, so `run.py` compares its
output as numbers within $10^{-8}$. The other 4 tests must give the same bytes.

## The programs

Each program of another language is the fastest one on the site that runs on
1 thread and has no hand-written SIMD, since Math has neither threads nor SIMD.
The number is the number of the program on the site.

| test          | C      | C++    | Rust | Swift | Go |
| ------------- | ------ | ------ | ---- | ----- | -- |
| binarytrees   | gcc #1 | g++ #2 | #5   | #4    | #6 |
| spectralnorm  | gcc #8 | g++ #1 | #5   | #8    | #1 |
| nbody         | gcc #6 | g++ #9 | #3   | #6    | #3 |
| fannkuchredux | gcc #3 | g++ #3 | #4   | #8    | #8 |
| fasta         | gcc #3 | g++ #2 | #3   | #8    | #1 |

The site has no such program for 4 of them, so these run the fastest plain
program on 1 thread:

- Swift binarytrees makes its trees in a plain loop, not on a `DispatchQueue`.
- Rust binarytrees, spectralnorm and fannkuchredux use plain iterators in
  place of `rayon`.

Other changes, so the programs build on macOS and with Rust 2024:

- C binarytrees has no `#include <malloc.h>`, a header macOS does not have.
- Swift nbody imports `Darwin`, the macOS name of `Glibc`.
- Rust fasta names a function `r#gen`, since `gen` is a keyword in Rust 2024.

Each changed program says so in its first comment. Rust binarytrees keeps
its `bumpalo` arena, which frees a whole tree at once. Every other program
frees its trees node by node.

The flags are the ones of the site, with `-mcpu=native` and
`target-cpu=native` in place of `-march=ivybridge`. C and C++ build with Apple
clang, Swift with `-Ounchecked -wmo`, Rust with the `deploy` profile.

The `rust` project has its own `[workspace]`, so `make check` of the compiler
does not format or lint the code of the site. The programs of the site keep
their own style. The license of the site is in `LICENSE`.

## Results

kotik, an Apple M4 Pro, with Apple clang 17.0.0, Swift 6.2.4, Go 1.27.5,
rustc 1.101.0-nightly and the math installed there. The best of 3 runs at
the official size, in seconds:

| test          | C     | C++   | Rust  | Swift | Go    | Math   |
| ------------- | ----- | ----- | ----- | ----- | ----- | ------ |
| binarytrees   | 6.53  | 7.77  | 1.46  | 21.82 | 7.17  | 11.86  |
| spectralnorm  | 0.81  | 0.76  | 0.32  | 0.84  | 2.41  | 2.86   |
| nbody         | 1.47  | 1.26  | 1.20  | 1.56  | 1.49  | 19.35  |
| fannkuchredux | 20.09 | 19.52 | 13.83 | 20.66 | 20.85 | 112.19 |
| fasta         | 0.55  | 0.68  | 1.16  | 5.91  | 2.45  | 3.99   |
| x fastest     | 1.82  | 1.87  | 1.16  | 3.82  | 3.15  | 9.28   |

The last row is the geometric mean over the 5 tests of the time divided by the
fastest time of that test.

- Math is 7 to 16 times slower than the fastest. It is faster than Swift on
  binarytrees and fasta, and close to Go on spectralnorm.
- nbody is the worst test of Math, at 16 times Rust. Where the time goes is
  not profiled yet.
- The load of kotik was 1.9 to 3.1 during these runs, so other far jobs ran
  at the same time. How much that moved a time is not checked.

## Writing Math here

- Math has `+=` and `++` but no `-=`, so the programs write `x = x - y`.
- A new heap given straight to a `Weak` parameter is freed before the
  function reads it. `check(tree(depth))` stops with
  `the Node of this Weak is gone`, so binarytrees keeps each tree in a local
  first.
- `a` and `b` name the values a function takes, so no local can use them.
- Math prints a number in its shortest exact form. nbody and spectralnorm
  print 9 decimals with a small `fixed` function.

## The other tests of the site

- mandelbrot writes a binary image. Math has no function that writes a byte
  above 127 to stdout, `letter(200)` gives 2 bytes of UTF-8. `import C { putchar I32 -> I32 }`
  writes raw bytes and works.
- k-nucleotide and reverse-complement read stdin line by line. What they use
  is in Math: `read_line`, dictionaries and `sorted_by`, and `putchar` for the
  bytes of reverse-complement. They are not written yet, so no run proves it.
- pidigits needs big integers. GMP through `import C` handles works, but GMP
  is in `/opt/homebrew/lib`, where the linker does not look. It waits for the
  roadmap entry on library folders.
- regex-redux needs a regex engine. PCRE2 is on kotik, but its match places
  are numbers in C memory that `import C` cannot read.
