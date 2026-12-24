import csv
import os
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from html import escape
from pathlib import Path
from statistics import geometric_mean, median
from typing import Final

REFERENCES: Final = ("C", "C++", "Rust", "Go", "C#", "C#-AOT")
LANGUAGES: Final = (*REFERENCES, "Swift", "Hilen")


@dataclass(frozen=True, slots=True)
class Sample:
    wall: float
    cpu: float
    peak: int


@dataclass(frozen=True, slots=True)
class Result:
    test: str
    size: str
    language: str
    wall: float
    deviation: float
    cpu: float
    peak: float

    @property
    def key(self) -> tuple[str, str, str]:
        return self.test, self.size, self.language


def summarize(folder: Path, rounds: int) -> tuple[Result, ...]:
    groups: dict[tuple[str, str, str], list[Sample]] = {}
    with (folder / "samples.csv").open(newline="") as stream:
        for row in csv.DictReader(stream):
            if row["phase"] == "measure":
                key = row["test"], row["size"], row["language"]
                groups.setdefault(key, []).append(
                    Sample(float(row["wall_s"]), float(row["cpu_s"]), int(row["peak_bytes"]))
                )
    results: list[Result] = []
    for key, samples in groups.items():
        if len(samples) != rounds:
            msg = f"incomplete measurements for {key}"
            raise ValueError(msg)
        wall = median(s.wall for s in samples)
        results.append(Result(*key, wall, median(abs(s.wall - wall) for s in samples),
                              median(s.cpu for s in samples), median(s.peak for s in samples)))
    with (folder / "builds.csv").open(newline="") as stream:
        expected = {(row["test"], row["language"]) for row in csv.DictReader(stream)}
    if not results or expected != {(r.test, r.language) for r in results}:
        msg = f"incomplete run in {folder}"
        raise ValueError(msg)
    return tuple(sorted(results, key=lambda r: (r.test, r.wall)))


def _machine(folder: Path) -> str:
    return (folder / "environment.txt").read_text().partition("\nrevision ")[0].strip()


def _references(folder: Path, baseline: Path, current: Sequence[Result], rounds: int) -> tuple[Result, ...]:
    machine = _machine(folder)
    if not machine or machine != _machine(baseline):
        msg = f"baseline machine differs from this run: {baseline}"
        raise ValueError(msg)
    measured = {r.language for r in current}
    needed = {(r.test, r.size, lang) for r in current for lang in REFERENCES if lang not in measured}
    saved = {r.key: r for r in summarize(baseline, rounds)}
    if not needed or not needed.issubset(saved):
        msg = f"baseline lacks matching tests, sizes or languages: {baseline}"
        raise ValueError(msg)
    return tuple(saved[key] for key in sorted(needed))


def find_baseline(root: Path, folder: Path, rounds: int) -> Path | None:
    current = summarize(folder, rounds)
    candidates = sorted(root.glob("*/builds.csv"), key=lambda p: p.stat().st_mtime_ns, reverse=True)
    for path in candidates:
        candidate = path.parent
        if candidate.resolve() == folder.resolve() or not (candidate / "summary.csv").is_file():
            continue
        try:
            _references(folder, candidate, current, rounds)
        except (OSError, ValueError, KeyError, csv.Error):
            continue
        return candidate
    return None


def _label(language: str) -> str:
    return "C# Native AOT" if language == "C#-AOT" else language


def _table(results: Sequence[Result], title: str, display: Callable[[Result], str]) -> str:
    cells = {r.key: r for r in results}
    languages = [lang for lang in LANGUAGES if any(r.language == lang for r in results)]
    header = "".join(f"<th>{_label(lang)}</th>" for lang in languages)
    lines = [f"<h2>{title}</h2><div class=scroll><table><thead><tr><th>Test</th><th>Input</th>{header}</tr></thead><tbody>"]
    for test, size in sorted({(r.test, r.size) for r in results}):
        lines.append(f"<tr><th>{escape(test)}</th><td>{escape(size)}</td>")
        for language in languages:
            cell = cells.get((test, size, language))
            value = display(cell) if cell else "-"
            style = " class=current" if language == "Hilen" else ""
            lines.append(f"<td{style}>{value}</td>")
        lines.append("</tr>")
    return "".join(lines) + "</tbody></table></div>"


def _relative(results: Sequence[Result]) -> str:
    bases = {(r.test, r.size): r.wall for r in results if r.language == "C"}
    tests = {(r.test, r.size) for r in results}
    if bases.keys() != tests:
        return ""
    ratios = {r.key: r.wall / bases[r.test, r.size] for r in results}
    lines = ["<h2>Geometric mean of elapsed time relative to C</h2>",
             "<table><thead><tr><th>Language</th><th>All tests</th>"]
    omit_calls = any(name == "calls" for name, _ in tests) and any(name != "calls" for name, _ in tests)
    if omit_calls:
        lines.append("<th>Without recursive Fibonacci</th>")
    lines.append("</tr></thead><tbody>")
    for language in LANGUAGES:
        values = [r for r in results if r.language == language]
        if len(values) != len(tests):
            continue
        mean = geometric_mean(ratios[r.key] for r in values)
        print(f"{_label(language)} geometric mean relative to C {mean:.3f}x")
        lines.append(f"<tr><th>{_label(language)}</th><td>{mean:.3f}x</td>")
        if omit_calls:
            reduced = geometric_mean(ratios[r.key] for r in values if r.test != "calls")
            lines.append(f"<td>{reduced:.3f}x</td>")
        lines.append("</tr>")
    lines.append("</tbody></table>")
    lines.append(_table(results, "Elapsed time relative to C", lambda r: f"{ratios[r.key]:.3f}x"))
    return "".join(lines)


def _chart(results: Sequence[Result], title: str, values: Sequence[float]) -> str:
    largest = max(values)
    lines = [f"<h3>{title}</h3>"]
    for result, value in zip(results, values, strict=True):
        color = "hilen" if result.language == "Hilen" else "other"
        width = 100 * value / largest if largest else 0
        lines.append(
            f'<div class="row"><span>{escape(_label(result.language))}</span>'
            f'<div><div class="{color}" style="width:{width:.3f}%"></div></div>'
            f'<span>{value:,.2f}</span></div>'
        )
    return "".join(lines)


def report(folder: Path, rounds: int, previous: Path | None, *, baseline: Path | None = None):
    results = summarize(folder, rounds)
    before = {r.key: r.wall for r in summarize(previous, rounds)} if previous else {}
    if previous and not any(r.key in before for r in results):
        msg = "no matching test, size and language in the two runs"
        raise ValueError(msg)
    reference = folder / "baseline.txt"
    if baseline is None and reference.is_file():
        baseline = folder / reference.read_text().strip()
    saved: tuple[Result, ...] = ()
    if baseline is not None:
        saved = _references(folder, baseline, results, rounds)
        results = tuple(sorted((*results, *saved), key=lambda r: (r.test, r.wall)))
        reference.write_text(os.path.relpath(baseline.resolve(), folder.resolve()) + "\n")
    reused = {r.key for r in saved}
    page = ["""<!doctype html><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Hilen benchmarks</title>
<style>
body{font:16px system-ui;color:#162739;background:#f4f6fa;max-width:1050px;margin:3em auto;padding:0 1em}
.scroll{overflow:auto}table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums;background:white}
td,th{padding:.45em .65em;text-align:right;border-bottom:1px solid #dfe7ed;white-space:nowrap}
th:first-child{text-align:left}thead{background:#20364b;color:white}.current{background:#dcf4eb;font-weight:600}
details{background:white;padding:1em;border-radius:12px;margin:1em 0}
summary{font-size:1.15em;font-weight:600;cursor:pointer}
.row{display:grid;grid-template-columns:8em 1fr 6em;gap:.5em;align-items:center;margin:.3em 0}
.row span:last-child{text-align:right;font-variant-numeric:tabular-nums}
.other,.hilen{height:12px;background:#859ab6;border-radius:3px}.hilen{background:#007965}
pre{white-space:pre-wrap;overflow-wrap:anywhere}
</style><h1>Hilen benchmarks</h1>""",
            f"<p>Medians of {rounds} runs per program. Times include process startup. "
            "Lower values are better. Expand a test to see its charts.</p>"]
    if baseline is not None:
        languages = ", ".join(_label(lang) for lang in REFERENCES if any(r.language == lang for r in saved))
        note = f"Reused {languages} from {baseline.name}."
        print(note)
        page.append(f"<p>{escape(note)}</p>")
    if any(r.language == "C#-AOT" for r in results):
        page.append("<p>C# runs through .NET. C# Native AOT runs an executable compiled ahead of time.</p>")
    page.append(_relative(results))
    page.append(_table(results, "Median elapsed time in ms", lambda r: f"{r.wall * 1000:,.3f}"))
    page.append(_table(results, "Median absolute deviation as a share of elapsed time", lambda r: f"{100 * r.deviation / r.wall:.1f}%"))
    page.append(_table(results, "Median peak memory in MiB", lambda r: f"{r.peak / 2**20:,.2f}"))
    page.append(_table(results, "Median processor time in ms", lambda r: f"{r.cpu * 1000:,.3f}"))
    tests = sorted({(r.test, r.size) for r in results})
    print("test            language        median ms   deviation ms   cpu ms   peak MiB   vs C   change")
    with (folder / "summary.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(("test", "size", "language", "wall_s", "mad_s", "cpu_s", "peak_bytes",
                         "relative_to_c", "change_percent", "source"))
        for test, size in tests:
            group = [r for r in results if (r.test, r.size) == (test, size)]
            base = next((r.wall for r in group if r.language == "C"), None)
            page.append(f"<details><summary>{escape(test)} &middot; {escape(size)}</summary>")
            page.append(_chart(group, "Elapsed time in milliseconds", [r.wall * 1000 for r in group]))
            page.append(_chart(group, "Peak memory in MiB", [r.peak / 2**20 for r in group]))
            page.append("</details>")
            for r in group:
                ratio = r.wall / base if base is not None else None
                change = 100 * (r.wall / before[r.key] - 1) if r.key in before and r.key not in reused else None
                origin = baseline.name if baseline is not None and r.key in reused else folder.name
                writer.writerow((*r.key, r.wall, r.deviation, r.cpu, r.peak, ratio, change, origin))
                relative = f"{ratio:.2f}x" if ratio is not None else "-"
                delta = f"{change:+.1f}%" if change is not None else "-"
                print(f"{test:<15} {_label(r.language):<14} {r.wall*1000:10.2f} {r.deviation*1000:14.2f}"
                      f" {r.cpu*1000:8.2f} {r.peak/2**20:10.2f} {relative:>6} {delta:>8}")
    environment = (folder / "environment.txt").read_text()
    page.append(f"<details><summary>Environment</summary><pre>{escape(environment)}</pre></details>")
    if baseline is not None:
        prior = (baseline / "environment.txt").read_text()
        page.append(f"<details><summary>Reference environment</summary><pre>{escape(prior)}</pre></details>")
    (folder / "report.html").write_text("\n".join(page))
