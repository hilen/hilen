#!/usr/bin/env -S uv run -q --no-dev
import argparse
import csv
import hashlib
import os
import platform
import random
import shlex
import subprocess
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from typing import Final

from run import BUILT, ROOT, RUNS, WARMUPS, ScriptError, Timing, measure, run_main


@dataclass(frozen=True, slots=True)
class Case:
    name: str
    source: str
    args: tuple[str, ...]


CASES: Final = (
    Case("request", "programs/requests.hl", ("1", "2000000")),
    Case("batch", "programs/requests.hl", ("4096", "500")),
    Case("four workers", "programs/requests.hl", ("0", "300000")),
    Case("escaping", "programs/escape.hl", ("100000",)),
    Case("records", "programs/records.hl", ("50000",)),
    Case("ascii", "programs/decoding.hl", ("10000", "status: complete\n")),
    Case("unicode", "programs/decoding.hl", ("1500", "Žemė 東京 München\n")),
    Case("multibyte", "programs/decoding.hl", ("1500", "日本語の文章と絵文字🍐")),
    Case("words", "programs/words.hl", ("300", "../compiler/emit_values.hl")),
    Case("binarytrees", "binarytrees/binarytrees.hl", ("17",)),
    Case("fasta", "fasta/fasta.hl", ("1000000",)),
    Case("fannkuch", "fannkuchredux/fannkuchredux.hl", ("10",)),
    Case("nbody", "nbody/nbody.hl", ("2000000",)),
    Case("spectralnorm", "spectralnorm/spectralnorm.hl", ("1800",)),
)


def _build(compiler: Path, source: Path, folder: Path) -> Path:
    native = "-mcpu=native" if platform.machine() in {"arm64", "aarch64"} else "-march=native"
    subprocess.run([compiler, "--release", native, source, folder], cwd=ROOT, check=True)
    return folder / "program"


def _verify(commands: Sequence[tuple[str, ...]], folder: Path) -> str:
    digests: list[str] = []
    for command in commands:
        with (folder / "output").open("w+b") as output:
            subprocess.run(command, cwd=ROOT, stdout=output, check=True)
            output.seek(0)
            digests.append(hashlib.file_digest(output, "sha256").hexdigest())
    if len(set(digests)) != 1:
        msg = f"outputs differ for {commands}"
        raise ScriptError(msg)
    return digests[0]


def _order(count: int) -> list[int]:
    sides = [index % 2 for index in range(count)]
    random.Random(42).shuffle(sides)
    return sides


def _compare(folder: Path, timer: Path, name: str, commands: tuple[tuple[str, ...], ...]):
    digest = _verify(commands, timer.parent)
    samples: tuple[list[Timing], list[Timing]] = ([], [])
    order = _order(WARMUPS) + _order(RUNS)
    with (folder / "samples.csv").open("a", newline="") as stream:
        writer = csv.writer(stream)
        for number, first in enumerate(order, 1 - WARMUPS):
            for side in (first, 1 - first):
                timing = measure(timer, commands[side])
                if number > 0:
                    samples[side].append(timing)
                writer.writerow((name, ("before", "after")[side], number, timing.wall, timing.cpu,
                                 timing.peak_bytes, os.getloadavg()[0]))
    old, new = (median(t.wall for t in group) for group in samples)
    old_peak, new_peak = (median(t.peak_bytes for t in group) for group in samples)
    change = 100 * (new / old - 1)
    wins = sum(right.wall < left.wall for left, right in zip(*samples, strict=True))
    print(f"{name:<18} {1000*old:9.2f} {1000*new:9.2f} {change:+7.1f}% "
          f"{old_peak / 2**20:8.2f} {new_peak / 2**20:8.2f}")
    with (folder / "summary.csv").open("a", newline="") as stream:
        csv.writer(stream).writerow((name, old, new, change, old_peak, new_peak, wins, digest))


def _run(folder: Path, before: Path, after: Path, cases: Sequence[Case]):
    folder.mkdir(parents=True)
    (folder / "samples.csv").write_text("case,version,round,wall_s,cpu_s,peak_bytes,load\n")
    (folder / "summary.csv").write_text(
        "case,before_s,after_s,change_percent,before_bytes,after_bytes,after_wins,output_sha256\n"
    )
    print("case               before ms  after ms   change   before MiB  after MiB")
    with TemporaryDirectory(dir=BUILT) as temp:
        work = Path(temp)
        timer = work / "measure"
        subprocess.run(["cc", "-O2", ROOT / "measure.c", "-o", timer], check=True)
        built: dict[tuple[Path, Path], Path] = {}
        with (folder / "environment.txt").open("w") as log:
            print(platform.uname(), before, after, sep="\n", file=log)
            print(subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True), file=log)
            for case in cases:
                commands: list[tuple[str, ...]] = []
                for tool in (before, after):
                    binary = tool
                    if case.source:
                        source = (ROOT / case.source).resolve()
                        key = tool, source
                        if key not in built:
                            print(source, hashlib.sha256(source.read_bytes()).hexdigest(), file=log)
                            built[key] = _build(tool, source, work / str(len(built)))
                        binary = built[key]
                    command = (str(binary), *case.args)
                    print(case.name, shlex.join(command), hashlib.sha256(binary.read_bytes()).hexdigest(), file=log)
                    commands.append(command)
                _compare(folder, timer, case.name, tuple(commands))


def main() -> int:
    parser = argparse.ArgumentParser(description="Compare two Hilen compilers on identical inputs.")
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--save", required=True, type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--case", action="append", choices=[c.name for c in CASES])
    mode.add_argument("--source", nargs=argparse.REMAINDER,
                      help="compile a single Hilen file with both compilers, followed by its arguments")
    mode.add_argument("--executables", nargs=argparse.REMAINDER,
                      help="run the two executables directly with these arguments from benchmarks/")
    args = parser.parse_args()
    cases = tuple(c for c in CASES if not args.case or c.name in args.case)
    if args.source is not None:
        if not args.source or not Path(args.source[0]).is_file():
            parser.error("--source needs a Hilen file")
        path = Path(args.source[0]).resolve()
        cases = (Case(path.stem, str(path), tuple(args.source[1:])),)
    elif args.executables is not None:
        cases = (Case("application", "", tuple(args.executables)),)
    BUILT.mkdir(exist_ok=True)
    _run(Path(args.save), Path(args.before).resolve(), Path(args.after).resolve(), cases)
    return 0


if __name__ == "__main__":
    run_main(main)
