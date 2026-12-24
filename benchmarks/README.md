# Benchmarks

Compare Hilen, C, C++, Rust, Go and C# on five tests from
[The Computer Language Benchmarks Game](https://benchmarksgame-team.pages.debian.net/benchmarksgame/).
C# runs under .NET and as a native executable. Swift is optional.

## Run

Start a run only when the user asks for one. On a Linux builder with Nix,
[shell.nix](shell.nix) builds the compiler from the checkout and provides
the tools for the default languages. Native .NET builds need access to
the runtime packages.

```sh
far 'cd benchmarks && nix-shell --run "./run.py --check"'
far 'cd benchmarks && nix-shell --run "./run.py --quick --save target/first"'
far 'cd benchmarks && nix-shell --run "./run.py --quick --compare target/first"'
```

Without Nix, build the compiler with `make driver` first. The default is
`target/self-host/hl`. Set `HILEN_TEST_COMPILER` to select another executable.
Use uv with Python 3.14 and install the compilers for the selected languages.
Rust uses the toolchain in [rust-toolchain.toml](rust-toolchain.toml).
C# uses .NET 10.

Pass test names to select tests. Repeat `--language` to select languages.
Use `--check` for small inputs or `--check-full` for small and official inputs
without timing. A timed run checks small and timed outputs first. For large
FASTA output, the fixture holds the SHA-256 digest.

The default uses official inputs. `--quick` uses the shorter inputs below.
Each round starts a fresh process for each program in shuffled order.
Two warmup rounds precede ten measured rounds. Results include startup and
exclude compilation. Timed output goes to `/dev/null`.

Each run saves the environment, build commands, binary sizes, raw measurements,
a summary and an HTML report. The summary gives median elapsed time, median
absolute deviation, processor time and peak resident memory. `--report DIR`
reads a saved run. Comparisons match the test, size and language.

## Compare compilers

[compare.py](compare.py) builds the same source with both compilers and
checks that the outputs match before timing. Use the same builder for both.
The default includes the five tests and [ordinary workloads](programs).
Use `--source` for one Hilen file or `--executables` for two existing programs.
Program arguments come last. Programs run from the benchmarks folder.

```sh
./compare.py /path/to/old/hl /path/to/new/hl --save target/comparison
./compare.py /path/to/old/hl /path/to/new/hl --save target/one --source programs/records.hl 50000
```

A cross-language score compares these implementations. Algorithms differ.
For example, Hilen and C use a lookup table in FASTA. To measure a compiler
change separately from a rewrite, use the same source on both sides.

## The tests

| test | workload | small | quick | official |
| --- | --- | --- | --- | --- |
| binarytrees | heap allocation and release | 10 | 17 | 21 |
| spectralnorm | floating point arrays | 100 | 1800 | 5500 |
| nbody | floating point structures | 1000 | 2000000 | 50000000 |
| fannkuchredux | integers in small arrays | 7 | 10 | 12 |
| fasta | sequence generation and output | 1000 | 1000000 | 25000000 |

The site checks n-body with `ndiff -abserr 1.0e-8`, so `run.py` compares its
output as numbers within $10^{-8}$. The other 4 tests must give the same bytes.

## The programs

The table lists the source program numbers for C, C++, Swift and Go.
The Rust and C# implementations live alongside the Hilen programs.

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

C and C++ use Clang with `-O3`. Swift uses `-O -wmo`. Hilen uses `--release`.
C, C++, Rust and Hilen target the processor of the builder.
The programs from the site use the license in [LICENSE](LICENSE).

## Writing Hilen here

- Hilen has `+=` and `++` but no `-=`, so the programs write `x = x - y`.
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
