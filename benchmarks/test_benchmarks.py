import csv
import hashlib
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from compare import _order, _verify
from report import report, summarize
from run import DIGEST, EXTRA, TESTS, ScriptError, _expected, _same


class CompareTests(TestCase):
    def test_equal_number_of_first_runs(self):
        order = _order(10)
        self.assertEqual(order.count(0), 5)
        self.assertEqual(order.count(1), 5)
        self.assertEqual(len(_order(3)), 3)

    def test_different_program_output_stops_timing(self):
        with TemporaryDirectory() as temp:
            first = (sys.executable, "-c", "print(1)")
            second = (sys.executable, "-c", "print(2)")
            _verify((first, first), Path(temp))
            with self.assertRaises(ScriptError):
                _verify((first, second), Path(temp))


class ValidationTests(TestCase):
    def test_numeric_tolerance(self):
        test = next(test for test in TESTS if test.name == "nbody")
        self.assertTrue(_same(test, b"0.000000001", b"0"))
        self.assertFalse(_same(test, b"0.0000001", b"0"))
        self.assertFalse(_same(test, b"0 1", b"0"))
        self.assertFalse(_same(test, b"nan", b"0"))

    def test_fixtures(self):
        for test in TESTS:
            for size in (test.check_size, test.quick, test.size):
                expected = _expected(test, size)
                if test.name == "empty":
                    self.assertEqual(expected, b"")
                else:
                    self.assertTrue(expected)
                if test.name in DIGEST:
                    self.assertEqual(len(bytes.fromhex(expected.decode())), 32)
                if test.tolerance is None:
                    self.assertFalse(_same(test, expected + b"\n", expected))

    def test_digits_include_integer_part(self):
        digits = next(test for test in EXTRA if test.name == "pidigits")
        first = b"3141592653\t:10\n5897932384\t:20\n6264338327\t:30\n"
        self.assertEqual(_expected(digits, "30").decode().strip(), hashlib.sha256(first).hexdigest())

    def test_shared_inputs(self):
        growth = next(test for test in EXTRA if test.name == "growth")
        data = next(test for test in EXTRA if test.name == "json")
        self.assertEqual(_expected(growth, "50"), _expected(data, "50"))


def _results(folder: Path, size: int, last: int):
    folder.mkdir()
    (folder / "environment.txt").write_text("test")
    (folder / "builds.csv").write_text("test,language\nnbody,Hilen\n")
    (folder / "samples.csv").write_text(
        "test,size,language,phase,round,wall_s,cpu_s,peak_bytes,load\n"
        f"nbody,{size},Hilen,warmup,1,100,100,100,0\n"
        f"nbody,{size},Hilen,measure,1,2,1,16,0\n"
        f"nbody,{size},Hilen,measure,2,{last},3,32,0\n"
    )


class ReportTests(TestCase):
    def test_summary_excludes_warmup(self):
        with TemporaryDirectory() as temp:
            folder = Path(temp) / "run"
            _results(folder, 100, 4)
            result, = summarize(folder, 2)
            self.assertEqual(result.wall, 3)
            self.assertEqual(result.deviation, 1)
            self.assertEqual(result.cpu, 2)
            self.assertEqual(result.peak, 24)
            with self.assertRaises(ValueError):
                summarize(folder, 3)

    def test_comparison_requires_matching_input(self):
        with TemporaryDirectory() as temp:
            old = Path(temp) / "old"
            new = Path(temp) / "new"
            other = Path(temp) / "other"
            _results(old, 100, 6)
            _results(new, 100, 4)
            _results(other, 200, 4)
            report(new, 2, old)
            with (new / "summary.csv").open(newline="") as stream:
                row = next(csv.DictReader(stream))
                self.assertEqual(row["change_percent"], "-25.0")
                self.assertEqual(row["relative_to_c"], "")
            with self.assertRaises(ValueError):
                report(new, 2, other)
