# Benchmarks

[run.py](run.py) compares 20 workloads in C, C++, Rust, Go, C# and Hilen.
C# runs under .NET and as a native executable. The first five tests come
from [The Computer Language Benchmarks Game](https://benchmarksgame-team.pages.debian.net/benchmarksgame/).
Only those five have optional Swift implementations. The other tests are
five local adaptations and ten practical workloads.

## Run

Start a run only when the user asks for one. For a table of saved results,
use `--report DIR`. This reads the measurements without building or timing.
For a compiler update, measure Hilen only. The default run builds and times
Hilen and fills the other six columns from a saved run when one matches.
Only refresh another language when the user asks for it.

On a Linux builder with Nix, [shell.nix](shell.nix) builds the compiler
from the checkout. The following commands show a saved run, measure Hilen
with quick inputs and compare a Hilen update with that run.

```sh
far 'cd benchmarks && ./run.py --report target/text-views'
far 'cd benchmarks && nix-shell --run "./run.py --quick --save target/current"'
far 'cd benchmarks && nix-shell --run "./run.py --quick --compare target/current"'
```

The runner looks under `target` for the newest complete reference run
with the same machine information, requested tests and input sizes.
If none matches, the table shows Hilen alone. Use `--baseline DIR` to
choose a reference run. An incompatible choice fails. Keep quick and
full inputs separate. Check the saved environment and program versions
before comparing implementations that have changed.

`samples.csv` and `builds.csv` cover only the new measurements.
`summary.csv` names the source of each row. `baseline.txt` points to the
saved run used by `--report`. Keep that folder beside the new run.
`--compare DIR` computes changes only for fresh measurements.

Use `--language hilen` to show Hilen alone. Repeat `--language` to select
other languages. Use `--all-languages` only for an explicit refresh of
all seven columns. C# Native AOT compiles to a native executable before
the run. The regular C# column starts the program through .NET. Native
.NET builds need access to the runtime packages.

Without Nix, build the compiler with `make driver` first. The default is
`target/self-host/hl`. Set `HILEN_TEST_COMPILER` to select another executable.
Use uv with Python 3.14 and install the compilers for the selected languages.
Rust uses the toolchain in [rust-toolchain.toml](rust-toolchain.toml).
C# uses .NET 10. The shared [extra programs](extra) for C, C++, Rust
and Hilen need the PCRE2 headers and 8-bit library. Rust also uses Clang
and `ar` for the [C interface](extra/patterns.c). The DNA inputs require
Clang to build the [FASTA generator](fasta/fasta.c).

Pass test names to select tests.
Use `--check` for small inputs or `--check-full` for small and full inputs
without timing. A timed run checks small and timed outputs first. The runner compares
digests for large FASTA output, Mandelbrot images, reverse complements
and pi digits. The [extra fixtures](expected) cover all three sizes.

The default uses full inputs. `--quick` uses the shorter inputs below.
Each round starts a fresh process for each program in shuffled order.
Two warmup rounds precede ten measured rounds. Results include startup and
exclude compilation. Timed output goes to `/dev/null`.

Each run saves the environment, build commands, binary sizes, raw measurements,
a summary and an HTML report. The tables show median elapsed time, median
absolute deviation, processor time and peak resident memory. When C results
are available the report shows the geometric mean relative to C, with and
without recursive Fibonacci. `--report DIR`
reads a saved run. Comparisons match the test, size and language.

## Compare compilers

[compare.py](compare.py) builds the same source with both compilers and
checks that the outputs match before timing. Use the same builder for both.
Its default set includes the first five tests and nine [ordinary workloads](programs).
Use `--source` for one Hilen file or `--executables` for two existing programs.
Program arguments come last. Programs run from the benchmarks folder.

```sh
./compare.py /path/to/old/hl /path/to/new/hl --save target/comparison
./compare.py /path/to/old/hl /path/to/new/hl --save target/one --source programs/records.hl 50000
```

A cross-language score compares these implementations. Algorithms differ.
For example, Hilen and C use a lookup table in FASTA. To measure a compiler
change separately from a rewrite, use the same source on both sides.

## Inputs

| test | workload | small | quick | full |
| --- | --- | --- | --- | --- |
| binarytrees | heap allocation and release | 10 | 17 | 21 |
| spectralnorm | floating point arrays | 100 | 1800 | 5500 |
| nbody | floating point structures | 1000 | 2000000 | 50000000 |
| fannkuchredux | integers in small arrays | 7 | 10 | 12 |
| fasta | sequence generation and output | 1000 | 1000000 | 25000000 |
| mandelbrot | square image width | 16 | 1024 | 2048 |
| knucleotide | DNA substring counts | 1000 | 100000 | 500000 |
| revcomp | reverse complement | 1000 | 1000000 | 5000000 |
| pidigits | decimal digits of pi | 30 | 1500 | 5000 |
| regexredux | DNA matches and replacements | 1000 | 100000 | 500000 |
| strings | alternating text appends | 50 | 500000 | 2000000 |
| words | words across 4093 possible keys | 100 | 300000 | 1000000 |
| growth | integers appended to an array | 50 | 2000000 | 8000000 |
| sorting | integers sorted | 50 | 20000 | 80000 |
| graph | vertices visited in breadth-first order | 64 | 1000000 | 4000000 |
| json | integers in a JSON array | 50 | 300000 | 1000000 |
| matrix | square matrix width | 8 | 320 | 640 |
| calls | recursive Fibonacci argument | 5 | 34 | 37 |
| lifetime | batches of 128 heap objects | 5 | 10000 | 50000 |
| empty | process startup | 0 | 0 | 0 |

The site checks n-body with `ndiff -abserr 1.0e-8`, so `run.py` compares its
output as numbers within $10^{-8}$. The other tests require matching bytes.

The runner prepares DNA, word and JSON files before timing. Reading them
is part of the measurement. DNA sizes are arguments to the FASTA generator.
Each language shares one executable for the 14 new workloads with output.
The [empty program](empty) has its own executable. The binary size and
build time of a shared executable apply to the entire group.

The DNA counting test reports raw counts in key order. Pi digits uses
the same decimal algorithm in each language. Go and C# use their own
regex engines. The JSON input has a fixed shape. Some versions parse
only this shape, while others use general readers. Recursive Fibonacci
depends heavily on how the native compiler simplifies recursion.

The geometric mean gives equal weight to each test relative to C.
Keep individual results visible. For a compiler change, use paired
runs with the same source, inputs, tools and build options. See the
[performance roadmap](../docs/roadmap/performance.md).

## The programs

For the first five tests, the table lists the source program numbers for C, C++, Swift and Go.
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
