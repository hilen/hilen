#!/usr/bin/env -S uv run -q --no-dev
import io
import os
import resource
import subprocess
import sys
import time
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from enum import Enum
from pathlib import Path
from types import TracebackType
from typing import Final, NoReturn, assert_never

ROOT: Final = Path(__file__).resolve().parent
RUST: Final = ROOT / "rust"
BUILT: Final = ROOT / "target"
RUNS: Final = 3
# The site checks n-body with `ndiff -abserr 1.0e-8`, the other tests with `diff`.
NBODY_TOLERANCE: Final = 1e-8


class ScriptError(Exception):
    pass


class Language(Enum):
    C = "C"
    CPP = "C++"
    RUST = "Rust"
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
    programs: tuple[Program, ...]
    tolerance: float | None = None


@dataclass(frozen=True, slots=True)
class Built:
    test: Test
    program: Program
    binary: Path


@dataclass(frozen=True, slots=True)
class Timing:
    wall: float
    cpu: float


def _programs(c: str, cpp: str, rust: str, swift: str, go: str) -> tuple[Program, ...]:
    return (
        Program(Language.C, c),
        Program(Language.CPP, cpp),
        Program(Language.RUST, rust),
        Program(Language.SWIFT, swift),
        Program(Language.GO, go),
        Program(Language.HILEN, "-"),
    )


TESTS: Final = (
    Test(
        "binarytrees",
        "10",
        "21",
        _programs("gcc #1", "g++ #2", "#5 1 thread", "#4 1 thread", "#6"),
    ),
    Test(
        "spectralnorm",
        "100",
        "5500",
        _programs("gcc #8", "g++ #1", "#5 1 thread", "#8", "#1"),
    ),
    Test(
        "nbody",
        "1000",
        "50000000",
        _programs("gcc #6", "g++ #9", "#3", "#6", "#3"),
        NBODY_TOLERANCE,
    ),
    Test(
        "fannkuchredux",
        "7",
        "12",
        _programs("gcc #3", "g++ #3", "#4 1 thread", "#8", "#8"),
    ),
    Test(
        "fasta",
        "1000",
        "25000000",
        _programs("gcc #3", "g++ #2", "#3", "#8", "#1"),
    ),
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


def _run_ok(command: Sequence[str], *, folder: Path = ROOT, env: dict[str, str] | None = None):
    done = subprocess.run(command, cwd=folder, env=env, capture_output=True, text=True, check=False)
    if done.returncode != 0:
        msg = f"{' '.join(command)} failed:\n{done.stdout}{done.stderr}"
        raise ScriptError(msg)


def _first_line(command: Sequence[str]) -> str:
    done = subprocess.run(command, capture_output=True, text=True, check=True)
    return (done.stdout or done.stderr).strip().splitlines()[0]


def _build_rust():
    env = dict(os.environ)
    env["RUSTFLAGS"] = "-C target-cpu=native"
    _run_ok(["cargo", "build", "--profile", "deploy"], folder=RUST, env=env)


def _build(test: Test, program: Program) -> Built:
    folder = ROOT / test.name
    out = BUILT / f"{test.name}-{program.language.name.lower()}"
    native = ["-pipe", "-O3", "-fomit-frame-pointer", "-mcpu=native"]
    match program.language:
        case Language.C:
            source = folder / f"{test.name}.c"
            _run_ok(["clang", *native, str(source), "-o", str(out), "-lm"])
        case Language.CPP:
            source = folder / f"{test.name}.cpp"
            _run_ok(["clang++", *native, "-std=c++17", str(source), "-o", str(out)])
        case Language.RUST:
            out = RUST / "target" / "deploy" / test.name
        case Language.SWIFT:
            source = folder / f"{test.name}.swift"
            _run_ok(["swiftc", str(source), "-Ounchecked", "-wmo", "-o", str(out)])
        case Language.GO:
            source = folder / f"{test.name}.go"
            _run_ok(["go", "build", "-o", str(out), str(source)])
        case Language.HILEN:
            # The profile `release`, with the CPU flag the C programs get.
            _run_ok(["hl", "--release", "-mcpu=native", str(folder / f"{test.name}.hl")])
            out = folder / "target" / test.name
        case _:
            assert_never(program.language)
    return Built(test, program, out)


def _same(test: Test, output: bytes, expected: bytes) -> bool:
    if test.tolerance is None:
        return output == expected
    got = [float(word) for word in output.split()]
    wanted = [float(word) for word in expected.split()]
    return len(got) == len(wanted) and all(
        abs(one - other) <= test.tolerance for one, other in zip(got, wanted, strict=True)
    )


def _check(built: Built):
    done = subprocess.run(
        [str(built.binary), built.test.check_size], capture_output=True, check=True
    )
    expected = (ROOT / built.test.name / "expected.txt").read_bytes()
    if not _same(built.test, done.stdout, expected):
        msg = f"{built.test.name} in {built.program.language.value} prints another output"
        raise ScriptError(msg)


def _time(built: Built) -> Timing:
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.perf_counter()
    subprocess.run([str(built.binary), built.test.size], stdout=subprocess.DEVNULL, check=True)
    wall = time.perf_counter() - start
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = after.ru_utime - before.ru_utime + after.ru_stime - before.ru_stime
    return Timing(wall, cpu)


def _picked(names: Sequence[str]) -> tuple[Test, ...]:
    if not names:
        return TESTS
    known = {test.name: test for test in TESTS}
    unknown = [name for name in names if name not in known]
    if unknown:
        msg = f"no test named {', '.join(unknown)}, the tests are {', '.join(known)}"
        raise ScriptError(msg)
    return tuple(known[name] for name in names)


def main() -> int:
    tests = _picked(sys.argv[1:])
    for command in (
        ["clang", "--version"],
        ["swiftc", "--version"],
        ["go", "version"],
        ["rustc", "--version"],
    ):
        print(_first_line(command))
    BUILT.mkdir(exist_ok=True)
    _build_rust()
    built = [_build(test, program) for test in tests for program in test.programs]
    for one in built:
        _check(one)
    print(f"all {len(built)} programs print the expected output, best of {RUNS} runs:")
    print(f"{'test':<14} {'language':<9} {'program':<12} {'secs':>8} {'cpu secs':>9} {'load':>5}")
    for one in built:
        load = os.getloadavg()[0]
        best = min((_time(one) for _ in range(RUNS)), key=lambda timing: timing.wall)
        print(
            f"{one.test.name:<14} {one.program.language.value:<9} {one.program.site_program:<12}"
            f" {best.wall:>8.2f} {best.cpu:>9.2f} {load:>5.1f}"
        )
    return 0


if __name__ == "__main__":
    run_main(main)
