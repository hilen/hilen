# Benchmarks

Hilen against C, C++, Swift and Go on 5 tests of
[The Computer Language Benchmarks Game](https://benchmarksgame-team.pages.debian.net/benchmarksgame/).
Each test folder holds 1 program per language and `expected.txt`, the output
the site gives for the small size.

## Run

Start a run only when the user asks for one.

Build the compiler first. Run the benchmarks on the same builder.

```sh
far make standalone
far 'cd benchmarks && ./run.py'
far 'cd benchmarks && ./run.py nbody fasta'
```

Use `./run.py --check` to verify the small outputs without timing the programs.

The full run builds every program, then runs each one at the small size and compares
its output with `expected.txt`. A wrong output stops it before any timing.
Then it runs each program 3 times at the official size, with its output sent
to `/dev/null`, and prints the best time, the CPU time of that run and the
load of the machine when the program started.

The runner uses `target/self-host/hl` from `make standalone`.
The builder also needs clang, swiftc, go and uv.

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
1 thread and has no hand-written SIMD.
The number is the number of the program on the site.

| test          | C      | C++    | Swift | Go |
| ------------- | ------ | ------ | ----- | -- |
| binarytrees   | gcc #1 | g++ #2 | #4    | #6 |
| spectralnorm  | gcc #8 | g++ #1 | #8    | #1 |
| nbody         | gcc #6 | g++ #9 | #6    | #3 |
| fannkuchredux | gcc #3 | g++ #3 | #8    | #8 |
| fasta         | gcc #3 | g++ #2 | #8    | #1 |

Swift binarytrees builds trees in a loop on one thread. The C program
omits the unavailable `malloc.h` header on macOS. Swift nbody imports
`Darwin` on macOS.

C and C++ use Apple clang with `-mcpu=native`. Swift uses
`-Ounchecked -wmo`. Hilen uses `--release` and `-mcpu=native`.
The programs from the site use the license in [LICENSE](LICENSE).

## Writing Hilen here

- Hilen has `+=` and `++` but no `-=`, so the programs write `x = x - y`.
- A new heap given straight to a `Weak` parameter is freed before the
  function reads it. `check(tree(depth))` stops with
  `the Node of this Weak is gone`, so binarytrees keeps each tree in a local
  first.
- A function whose head gives only the type of its value, like `tree I64`,
  calls that value `a`, so no local in it can be `a` or `b`.
- Hilen prints a number in its shortest exact form. nbody and spectralnorm
  print 9 decimals with a small `fixed` function.

## The other tests of the site

- mandelbrot writes a binary image. Hilen has no function that writes a byte
  above 127 to stdout, `letter(200)` gives 2 bytes of UTF-8. `import C <stdio.h> { putchar I32 -> I32 }`
  writes raw bytes and works.
- k-nucleotide and reverse-complement read stdin line by line. What they use
  is in Hilen: `read_line`, dictionaries and `sorted_by`, and `putchar` for the
  bytes of reverse-complement. They are not written yet, so no run proves it.
- pidigits needs big integers. GMP through `import C` handles works, but GMP
  is in `/opt/homebrew/lib`, where the linker does not look. It waits for the
  roadmap entry on library folders.
- regex-redux needs a regex engine. PCRE2 is on kotik, but its match places
  are numbers in C memory that `import C` cannot read.
