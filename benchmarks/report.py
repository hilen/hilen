import csv
from collections.abc import Sequence
from dataclasses import dataclass
from html import escape
from pathlib import Path
from statistics import geometric_mean, median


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


def _chart(results: Sequence[Result], title: str, values: Sequence[float]) -> str:
    largest = max(values)
    lines = [f"<h3>{title}</h3>"]
    for result, value in zip(results, values, strict=True):
        color = "hilen" if result.language == "Hilen" else "other"
        width = 100 * value / largest if largest else 0
        lines.append(
            f'<div class="row"><span>{escape(result.language)}</span>'
            f'<div><div class="{color}" style="width:{width:.3f}%"></div></div>'
            f'<span>{value:,.2f}</span></div>'
        )
    return "".join(lines)


def report(folder: Path, rounds: int, previous: Path | None):
    results = summarize(folder, rounds)
    before = {r.key: r.wall for r in summarize(previous, rounds)} if previous else {}
    if previous and not any(r.key in before for r in results):
        msg = "no matching test, size and language in the two runs"
        raise ValueError(msg)
    page = ["""<!doctype html><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Hilen benchmarks</title>
<style>
body{font:16px system-ui;color:#162739;background:#f4f6fa;max-width:780px;margin:3em auto;padding:0 1em}
details{background:white;padding:1em;border-radius:12px;margin:1em 0}
summary{font-size:1.15em;font-weight:600;cursor:pointer}
.row{display:grid;grid-template-columns:5em 1fr 6em;gap:.5em;align-items:center;margin:.3em 0}
.row span:last-child{text-align:right;font-variant-numeric:tabular-nums}
.other,.hilen{height:12px;background:#859ab6;border-radius:3px}.hilen{background:#007965}
pre{white-space:pre-wrap;overflow-wrap:anywhere}
</style><h1>Hilen benchmarks</h1>""",
            f"<p>Medians of {rounds} runs per program. Times include process startup. "
            "Lower values are better. Expand a test to see its results.</p>"]
    tests = sorted({(r.test, r.size) for r in results})
    ratios: dict[str, list[float]] = {}
    print("test            language   median ms   deviation ms   cpu ms   peak MiB   vs C   change")
    with (folder / "summary.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(("test", "size", "language", "wall_s", "mad_s", "cpu_s", "peak_bytes",
                         "relative_to_c", "change_percent"))
        for test, size in tests:
            group = [r for r in results if (r.test, r.size) == (test, size)]
            base = next((r.wall for r in group if r.language == "C"), None)
            page.append(f"<details open><summary>{escape(test)} &middot; {escape(size)}</summary>")
            page.append(_chart(group, "Elapsed time in milliseconds", [r.wall * 1000 for r in group]))
            page.append(_chart(group, "Peak memory in MiB", [r.peak / 2**20 for r in group]))
            page.append("</details>")
            for r in group:
                ratio = r.wall / base if base is not None else None
                if ratio is not None:
                    ratios.setdefault(r.language, []).append(ratio)
                change = 100 * (r.wall / before[r.key] - 1) if r.key in before else None
                writer.writerow((*r.key, r.wall, r.deviation, r.cpu, r.peak, ratio, change))
                relative = f"{ratio:.2f}x" if ratio is not None else "-"
                delta = f"{change:+.1f}%" if change is not None else "-"
                print(f"{test:<15} {r.language:<9} {r.wall*1000:10.2f} {r.deviation*1000:14.2f}"
                      f" {r.cpu*1000:8.2f} {r.peak/2**20:10.2f} {relative:>6} {delta:>8}")
    for lang, values in sorted(ratios.items()):
        if len(values) == len(tests):
            print(f"{lang} geometric mean relative to C {geometric_mean(values):.3f}x")
    environment = (folder / "environment.txt").read_text()
    page.append(f"<details><summary>Environment</summary><pre>{escape(environment)}</pre></details>")
    (folder / "report.html").write_text("\n".join(page))
