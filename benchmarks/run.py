#!/usr/bin/env -S uv run -q --no-dev
import argparse
import csv
import hashlib
import io
import os
import platform
import random
import subprocess
import sys
import time
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, replace
from datetime import UTC, datetime
from enum import Enum
from pathlib import Path
from tempfile import TemporaryDirectory
from types import TracebackType
from typing import Final, NoReturn, assert_never

from report import find_baseline, report

ROOT: Final = Path(__file__).resolve().parent
BUILT: Final = ROOT / "target"
RUNS: Final = 10
WARMUPS: Final = 2
# The site checks n-body with `ndiff -abserr 1.0e-8`, the other tests with `diff`.
NBODY_TOLERANCE: Final = 1e-8


class ScriptError(Exception):
    pass


class Language(Enum):
    C = "C"
    CPP = "C++"
    RUST = "Rust"
    DOTNET = "C#"
    AOT = "C#-AOT"
    SWIFT = "Swift"
    GO = "Go"
    HILEN = "Hilen"


@dataclass(frozen=True, slots=True)
class Program:
    language: Language
    site_program: str


@dataclass(frozen=True, slots=True)
class Test:
    name: str
    check_size: str
    size: str
    quick: str
    programs: tuple[Program, ...]
    tolerance: float | None = None


@dataclass(frozen=True, slots=True)
class Built:
    test: Test
    program: Program
    binary: Path
    command: tuple[str, ...]
    build: tuple[str, ...]
    build_seconds: float


@dataclass(frozen=True, slots=True)
class Timing:
    wall: float
    cpu: float
    peak_bytes: int


def _programs(c: str, cpp: str, swift: str, go: str) -> tuple[Program, ...]:
    return (
        Program(Language.C, c),
        Program(Language.CPP, cpp),
        Program(Language.RUST, "-"),
        Program(Language.DOTNET, "-"),
        Program(Language.AOT, "-"),
        Program(Language.SWIFT, swift),
        Program(Language.GO, go),
        Program(Language.HILEN, "-"),
    )


def _extra(name: str, small: int, quick: int, full: int) -> Test:
    programs = tuple(p for p in _programs("-", "-", "-", "-") if p.language != Language.SWIFT)
    return Test(name, str(small), str(full), str(quick), programs)


EXTRA: Final = (
    _extra("mandelbrot", 16, 1024, 2048),
    _extra("knucleotide", 1000, 100000, 500000),
    _extra("revcomp", 1000, 1000000, 5000000),
    _extra("pidigits", 30, 1500, 5000),
    _extra("regexredux", 1000, 100000, 500000),
    _extra("strings", 50, 500000, 2000000),
    _extra("words", 100, 300000, 1000000),
    _extra("growth", 50, 2000000, 8000000),
    _extra("sorting", 50, 20000, 80000),
    _extra("graph", 64, 1000000, 4000000),
    _extra("json", 50, 300000, 1000000),
    _extra("matrix", 8, 320, 640),
    _extra("calls", 5, 34, 37),
    _extra("lifetime", 5, 10000, 50000),
)
DNA: Final = {"knucleotide", "revcomp", "regexredux"}
DIGEST: Final = {"mandelbrot", "revcomp", "pidigits"}


TESTS: Final = (
    Test(
        "binarytrees",
        "10",
        "21",
        "17",
        _programs("gcc #1", "g++ #2", "#4 1 thread", "#6"),
    ),
    Test(
        "spectralnorm",
        "100",
        "5500",
        "1800",
        _programs("gcc #8", "g++ #1", "#8", "#1"),
    ),
    Test(
        "nbody",
        "1000",
        "50000000",
        "2000000",
        _programs("gcc #6", "g++ #9", "#6", "#3"),
        NBODY_TOLERANCE,
    ),
    Test(
        "fannkuchredux",
        "7",
        "12",
        "10",
        _programs("gcc #3", "g++ #3", "#8", "#8"),
    ),
    Test(
        "fasta",
        "1000",
        "25000000",
        "1000000",
        _programs("gcc #3", "g++ #2", "#8", "#1"),
    ),
    *EXTRA,
    _extra("empty", 0, 0, 0),
)


def _report(kind: type[BaseException], error: BaseException, _trace: TracebackType | None):
    if issubclass(kind, KeyboardInterrupt):
        return
    print(f"Error: {error}", file=sys.stderr)


def run_main(main: Callable[[], int]) -> NoReturn:
    sys.excepthook = _report
    if isinstance(sys.stdout, io.TextIOWrapper):
        sys.stdout.reconfigure(line_buffering=True)
    sys.exit(main())


def _run_ok(command: Sequence[str]):
    done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
    if done.returncode != 0:
        msg = f"{' '.join(command)} failed:\n{done.stdout}{done.stderr}"
        raise ScriptError(msg)


def _first_line(command: Sequence[str]) -> str:
    done = subprocess.run(command, capture_output=True, text=True, check=True)
    return (done.stdout or done.stderr).strip().splitlines()[0]


def _compiler() -> Path:
    folder = ROOT.parent / "target" / "self-host"
    return Path(os.environ.get("HILEN_TEST_COMPILER", folder / "hl")).resolve()


def _build(test: Test, program: Program) -> Built:
    name = "extra" if test in EXTRA else test.name
    folder = ROOT / name
    out = BUILT / f"{name}-{program.language.name.lower()}"
    native = "-mcpu=native" if platform.machine() in {"arm64", "aarch64"} else "-march=native"
    flags = ["-O3", "-fomit-frame-pointer", native]
    command = (str(out),)
    start = time.perf_counter()
    match program.language:
        case Language.C:
            build = ["clang", *flags, f"{name}/{name}.c", "-o", str(out), "-lm"]
        case Language.CPP:
            build = ["clang++", *flags, "-std=c++17", f"{name}/{name}.cpp", "-o", str(out)]
        case Language.SWIFT:
            build = ["swiftc", f"{name}/{name}.swift", "-O", "-wmo", "-o", str(out)]
        case Language.GO:
            build = ["go", "build", "-o", str(out), f"{name}/{name}.go"]
        case Language.RUST:
            build = ["rustc", "-O", "-C", "target-cpu=native", f"{name}/{name}.rs", "-o", str(out)]
        case Language.DOTNET | Language.AOT:
            aot = program.language is Language.AOT
            build = [
                "dotnet", "publish", "Program.csproj", "-c", "Release",
                f"-p:TestName={name}", f"-p:PublishAot={str(aot).lower()}",
                "-p:UseSharedCompilation=false", "--artifacts-path", str(out / "build"),
                "-o", str(out / "publish"),
            ]
            out = out / "publish" / (name if aot else f"{name}.dll")
            command = (str(out),) if aot else ("dotnet", str(out))
        case Language.HILEN:
            with TemporaryDirectory(dir=BUILT) as directory:
                build = [str(_compiler()), "--release", native, str(folder / f"{name}.hl"), directory]
                _run_ok(build)
                (Path(directory) / "program").replace(out)
        case _:
            assert_never(program.language)
    if name == "extra":
        if program.language in {Language.C, Language.CPP}:
            build.append("-lpcre2-8")
        if program.language == Language.RUST:
            build.extend(["-L", str(BUILT), "-l", "static=patterns", "-l", "pcre2-8"])
    if program.language is not Language.HILEN:
        _run_ok(build)
    return Built(test, program, out, command, tuple(build), time.perf_counter() - start)


def _same(test: Test, output: bytes, expected: bytes) -> bool:
    if test.tolerance is None:
        return output == expected
    got = [float(word) for word in output.split()]
    wanted = [float(word) for word in expected.split()]
    return len(got) == len(wanted) and all(
        abs(one - other) <= test.tolerance for one, other in zip(got, wanted, strict=True)
    )


def _expected(test: Test, size: str) -> bytes:
    if test.name == "empty":
        return b""
    if test in EXTRA:
        return (ROOT / "expected" / f"{test.name}-{size}.txt").read_bytes()
    file = "expected.txt" if size == test.check_size else f"expected-{size}.txt"
    return (ROOT / test.name / file).read_bytes()


def _check(built: Built, size: str):
    test = built.test
    expected = _expected(test, size)
    with TemporaryDirectory(dir=BUILT) as directory:
        path = Path(directory) / "output"
        with path.open("wb") as stream:
            subprocess.run([*built.command, size], cwd=ROOT, stdout=stream, check=True)
        if test.name in DIGEST or (test.name == "fasta" and size != test.check_size):
            with path.open("rb") as stream:
                output = (hashlib.file_digest(stream, "sha256").hexdigest() + "\n").encode()
        else:
            output = path.read_bytes()
    if not _same(test, output, expected):
        msg = f"{test.name} {size} in {built.program.language.value} gave {output[:100]!r}, expected {expected[:100]!r}"
        raise ScriptError(msg)


def measure(timer: Path, command: Sequence[str]) -> Timing:
    output = subprocess.check_output([timer, *command], cwd=ROOT, text=True)
    wall, cpu, peak = output.split()
    return Timing(float(wall), float(cpu), int(peak))


def _environment(folder: Path, programs: Sequence[Built]):
    tools = {
        Language.C: ("clang", "--version"),
        Language.CPP: ("clang++", "--version"),
        Language.GO: ("go", "version"),
        Language.RUST: ("rustc", "--version"),
        Language.DOTNET: ("dotnet", "--version"),
        Language.AOT: ("dotnet", "--version"),
        Language.SWIFT: ("swiftc", "--version"),
    }
    languages = {b.program.language for b in programs}
    with (folder / "environment.txt").open("w") as stream:
        print(platform.uname(), file=stream)
        print("cores", os.cpu_count(), file=stream)
        if sys.platform == "darwin":
            print(_first_line(["sysctl", "-n", "machdep.cpu.brand_string"]), file=stream)
        elif Path("/proc/cpuinfo").exists():
            print(Path("/proc/cpuinfo").read_text().split("\n\n")[0], file=stream)
        print("revision", _first_line(["git", "rev-parse", "HEAD"]), file=stream)
        print(subprocess.check_output(["git", "status", "--short"], text=True), file=stream)
        for language, command in tools.items():
            if language in languages:
                print(language.value, _first_line(command), file=stream)
        if Language.DOTNET in languages or Language.AOT in languages:
            print(subprocess.check_output(["dotnet", "--list-runtimes"], text=True), file=stream)
        if Language.HILEN in languages:
            print("Hilen", _compiler(), file=stream)
            print("cc", _first_line(["cc", "--version"]), file=stream)
    with (folder / "builds.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(("test", "language", "build_s", "binary_bytes", "command", "sha256"))
        for b in programs:
            writer.writerow((b.test.name, b.program.language.value, b.build_seconds,
                             b.binary.stat().st_size, " ".join(b.build),
                             hashlib.sha256(b.binary.read_bytes()).hexdigest()))


def _measure(folder: Path, programs: Sequence[Built], *, quick: bool):
    rng = random.Random(42)
    with (folder / "samples.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(("test", "size", "language", "phase", "round", "wall_s", "cpu_s", "peak_bytes", "load"))
        for test in TESTS:
            group = [b for b in programs if b.test == test]
            if not group:
                continue
            size = test.quick if quick else test.size
            for phase, rounds in (("warmup", WARMUPS), ("measure", RUNS)):
                for number in range(1, rounds + 1):
                    rng.shuffle(group)
                    print(test.name, phase, number, "of", rounds)
                    for b in group:
                        load = os.getloadavg()[0]
                        sample = measure(BUILT / "measure", (*b.command, size))
                        writer.writerow((test.name, size, b.program.language.value, phase, number,
                                         sample.wall, sample.cpu, sample.peak_bytes, load))
                        stream.flush()


def _verify_full(built: Built):
    print("Checking", built.test.name, built.program.language.value)
    _check(built, built.test.size)


def _inputs(tests: Sequence[Test], *, quick: bool, check: bool):
    sizes = {(t.name, t.check_size) for t in tests}
    if not check:
        sizes.update((t.name, t.quick if quick else t.size) for t in tests)
    dna = {size for name, size in sizes if name in DNA}
    if dna:
        generator = BUILT / "generate"
        _run_ok(["clang", "-O3", "fasta/fasta.c", "-o", str(generator)])
        for size in dna:
            with (BUILT / f"dna-{size}").open("wb") as stream:
                subprocess.run([generator, size], cwd=ROOT, stdout=stream, check=True)
    for name, size in sizes:
        if name == "words":
            with (BUILT / f"words-{size}").open("w") as stream:
                for i in range(int(size)):
                    print(f"word{i * 7919 % 4093}", file=stream)
        if name == "json":
            with (BUILT / f"json-{size}").open("w") as stream:
                stream.write("[")
                stream.write(",".join(str(i * 7919 % 65521) for i in range(int(size))))
                stream.write("]")


def _build_all(tests: Sequence[Test], selected: Sequence[str]) -> list[Built]:
    shared: dict[Language, Built] = {}
    programs: list[Built] = []
    if any(t in EXTRA for t in tests) and "hilen" in selected:
        includes = [str(ROOT / "extra")]
        if current := os.getenv("CPATH", ""):
            includes.append(current)
        os.environ["CPATH"] = os.pathsep.join(includes)
    if any(t in EXTRA for t in tests) and "rust" in selected:
        _run_ok(["clang", "-O3", "-c", "extra/patterns.c", "-o", str(BUILT / "patterns.o")])
        _run_ok(["ar", "rcs", str(BUILT / "libpatterns.a"), str(BUILT / "patterns.o")])
    for test in tests:
        print("Building", test.name)
        for p in test.programs:
            if p.language.name.lower() not in selected:
                continue
            if test in EXTRA:
                if p.language not in shared:
                    shared[p.language] = _build(test, p)
                binary = shared[p.language]
                programs.append(replace(binary, test=test, command=(*binary.command, test.name)))
            else:
                programs.append(_build(test, p))
    return programs


def _arguments(argv: Sequence[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Measure Hilen and reuse matching saved results for the other languages.",
    )
    parser.add_argument("tests", nargs="*", metavar="TEST", help=", ".join(t.name for t in TESTS))
    languages = parser.add_mutually_exclusive_group()
    languages.add_argument("--language", action="append", choices=[lang.name.lower() for lang in Language],
                           help="measure only these languages, repeat to select more than one")
    languages.add_argument("--all-languages", action="store_true", help="refresh all seven languages")
    parser.add_argument("--baseline", type=Path, help="reuse comparison languages from this saved run")
    parser.add_argument("--quick", action="store_true", help="use shorter inputs")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="verify small outputs only")
    mode.add_argument("--check-full", action="store_true", help="verify small and full inputs without timing")
    parser.add_argument("--save", type=Path, help="new directory for measurements")
    mode.add_argument("--report", type=Path, help="summarize an existing run without building")
    parser.add_argument("--compare", type=Path, help="show time changes from a previous run")
    args = parser.parse_args(argv)
    if args.check_full and args.quick:
        parser.error("--check-full uses the full inputs")
    if args.baseline and (args.all_languages or args.check or args.check_full):
        parser.error("--baseline needs a timed update or --report")
    unknown = set(args.tests).difference(t.name for t in TESTS)
    if unknown:
        parser.error(f"unknown tests: {sorted(unknown)}")
    if args.all_languages:
        args.language = [lang.name.lower() for lang in Language if lang != Language.SWIFT]
    args.auto_baseline = not args.language and not args.baseline
    if not args.language:
        args.language = ["hilen"]
    return args


def main(argv: Sequence[str] | None = None) -> int:
    args = _arguments(argv)
    previous = Path(args.compare) if args.compare else None
    if args.report:
        report(Path(args.report), RUNS, previous, baseline=args.baseline)
        return 0
    names: set[str] = set(args.tests)
    selected = args.language
    BUILT.mkdir(exist_ok=True)
    tests = [t for t in TESTS if (not names or t.name in names)
             and any(p.language.name.lower() in selected for p in t.programs)]
    if not tests:
        msg = "no implementations for the selected languages"
        raise ScriptError(msg)
    _inputs(tests, quick=args.quick, check=args.check)
    programs = _build_all(tests, selected)
    for b in programs:
        _check(b, b.test.check_size)
    print(f"Small outputs verified for {len(programs)} programs")
    if args.check:
        return 0
    if args.check_full:
        with ThreadPoolExecutor(max_workers=3) as pool:
            for _ in pool.map(_verify_full, programs):
                pass
        print(f"Full outputs verified for {len(programs)} programs")
        return 0
    for b in programs:
        print("Checking", b.test.name, b.program.language.value)
        _check(b, b.test.quick if args.quick else b.test.size)
    _run_ok(["cc", "-O2", "measure.c", "-o", str(BUILT / "measure")])
    folder = Path(args.save) if args.save else BUILT / datetime.now(UTC).strftime("%Y%m%d-%H%M%S")
    folder.mkdir(parents=True)
    print("Saving results in", folder)
    _environment(folder, programs)
    _measure(folder, programs, quick=args.quick)
    baseline = args.baseline
    if args.auto_baseline:
        baseline = find_baseline(BUILT, folder, RUNS)
        if not baseline:
            print("No matching baseline. Showing Hilen only.")
    report(folder, RUNS, previous, baseline=baseline)
    return 0


if __name__ == "__main__":
    run_main(main)
