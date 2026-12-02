import csv
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
BENCH = os.path.dirname(HERE)
REPORT = os.path.join(BENCH, "report.py")
sys.path.insert(0, BENCH)

HEADER = ["protocol_sha256", "metric", "side", "runtime", "case", "level",
          "run", "sample", "value", "unit", "status", "note"]
SHA_A = "a" * 64
SHA_B = "b" * 64


def row(runtime="rust", metric="compute", case="propagation_path", level="",
        value=1.0, unit="ns_per_call", status="ok", note="", sha=SHA_A,
        run="1", sample="1"):
    side = "rust" if runtime.startswith("rust") else "csharp"
    return [sha, metric, side, runtime, case, level, run, sample,
            repr(value), unit, status, note]


class Env:
    def __init__(self, rows, name="a.csv", header=None):
        self.tmp = tempfile.TemporaryDirectory()
        self.results = os.path.join(self.tmp.name, "results")
        self.out = os.path.join(self.tmp.name, "out")
        os.makedirs(self.results)
        os.makedirs(self.out)
        with open(os.path.join(self.results, name), "w", newline="",
                  encoding="utf-8") as f:
            w = csv.writer(f)
            w.writerow(header or HEADER)
            w.writerows(rows)

    def run(self):
        return subprocess.run(
            [sys.executable, REPORT, self.results, self.out],
            capture_output=True, text=True, stdin=subprocess.DEVNULL)

    def md(self):
        with open(os.path.join(self.out, "results.md"), encoding="utf-8") as f:
            return f.read()

    def close(self):
        self.tmp.cleanup()


class ReportTests(unittest.TestCase):
    def test_stats(self):
        import report
        s = report.stats([1, 2, 3, 4, 100])
        self.assertEqual((s["median"], s["q1"], s["q3"], s["min"], s["max"], s["n"]),
                         (3, 2, 4, 1, 100, 5))

    def test_failed_cell(self):
        rows = [row("rust", metric="startup_t1", case="", unit="ms", value=5.0)]
        rows += [row("net48", metric="startup_t1", case="", unit="ms",
                     status="crashed", note="boom", run=str(i))
                 for i in range(4)]
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertEqual(r.returncode, 0, r.stderr)
        md = e.md()
        self.assertIn("failed 4 of 4", md)
        self.assertIn("startup_t1", md)

    def test_replaced_rows_not_in_stats(self):
        rows = [row("rust", value=v, sample=str(i))
                for i, v in enumerate([10.0, 20.0, 30.0])]
        rows.append(row("rust", value=999999.0, status="replaced",
                        note="crash", sample="9"))
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertEqual(r.returncode, 0, r.stderr)
        md = e.md()
        self.assertNotIn("999", md)
        self.assertIn("n=3", md)
        self.assertIn("replaced", md)
        self.assertIn("20.0 ns", md)

    def test_mixed_protocol_rejected(self):
        rows = [row(sha=SHA_A), row(sha=SHA_B, sample="2")]
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertNotEqual(r.returncode, 0)

    def test_pilot_rows_ignored(self):
        rows = [row(value=10.0),
                row(value=777777.0, note="pilot", sha=SHA_B, sample="2")]
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertEqual(r.returncode, 0, r.stderr)
        md = e.md()
        self.assertNotIn("777", md)
        self.assertIn("n=1", md)
        self.assertIn(SHA_A, md)

    def test_every_metric_reported(self):
        metrics = [("compute", "ns_per_call"), ("startup_t1", "ms"),
                   ("startup_t2", "ms"), ("ram_private_idle", "bytes"),
                   ("ram_peak_idle", "bytes"), ("cpu_core_pct", "pct"),
                   ("cpu_all_pct", "pct"), ("ram_private_load", "bytes"),
                   ("ram_peak_load", "bytes"), ("size_download", "bytes"),
                   ("size_installed", "bytes"), ("size_firstrun_data", "bytes")]
        rows = []
        for m, u in metrics:
            for rt in ("net48", "net8", "rust"):
                rows.append(row(rt, metric=m, unit=u, value=100.0,
                                case="propagation_path" if m == "compute" else "",
                                level="100" if "load" in m or "cpu" in m else ""))
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertEqual(r.returncode, 0, r.stderr)
        md = e.md()
        for m, _ in metrics:
            self.assertIn(m, md)
        for svg in ("compute", "startup", "cpu", "ram", "size"):
            self.assertTrue(os.path.exists(os.path.join(e.out, svg + ".svg")))
        self.assertIn("Limits", md)
        self.assertIn("1.00×", md)

    def test_rust_1t_rows_reported(self):
        rows = []
        for rt, v in (("net48", 400.0), ("net8", 200.0), ("rust", 100.0),
                      ("rust-1t", 800.0)):
            rows += [row(rt, value=v, sample=str(i)) for i in range(3)]
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertEqual(r.returncode, 0, r.stderr)
        md = e.md()
        self.assertIn("rust-1t", md)
        self.assertIn("800 ns", md)
        self.assertIn("rust-1t vs net48", md)
        self.assertIn("rust-1t vs net8", md)
        self.assertIn("2.00\u00d7", md)  # 800 / 400
        self.assertIn("4.00\u00d7", md)  # 800 / 200
        with open(os.path.join(e.out, "compute.svg"), encoding="utf-8") as f:
            svg = f.read()
        self.assertIn("Rust (1 thread)", svg)

    def test_empty_runtime_columns_render_dash(self):
        rows = [row("net48", metric="size_download", case="", unit="bytes",
                    value=1048576.0),
                row("rust", metric="size_download", case="", unit="bytes",
                    value=524288.0)]
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertEqual(r.returncode, 0, r.stderr)
        md = e.md()
        self.assertIn("\u2013", md)
        line = [l for l in md.splitlines() if l.startswith("| size_download")][0]
        self.assertNotIn("n/a", line)
        self.assertIn("| \u2013 |", line)

    def test_unknown_runtime_rejected(self):
        rows = [row("rust"), row("java", sample="2")]
        e = Env(rows)
        self.addCleanup(e.close)
        r = e.run()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("java", r.stderr)

    def test_table_separator_matches_header(self):
        e = Env([row("rust"), row("net48", sample="2")])
        self.addCleanup(e.close)
        self.assertEqual(e.run().returncode, 0)
        lines = e.md().splitlines()
        i = next(n for n, l in enumerate(lines) if l.startswith("| Metric"))
        self.assertEqual(lines[i].count("|"), lines[i + 1].count("|"))
        self.assertEqual(lines[i].count("|"), lines[i + 2].count("|"))

    def test_multiline_limits_kept_whole(self):
        e = Env([row("rust")])
        self.addCleanup(e.close)
        with open(os.path.join(e.out, "limits-notes.md"), "w",
                  encoding="utf-8") as f:
            f.write("# Notes\n\n- first line\n  continued here.\n"
                    "  - nested item\n    nested more.\n- second\n")
        self.assertEqual(e.run().returncode, 0)
        md = e.md()
        self.assertIn("- first line\n  continued here.\n  - nested item\n"
                      "    nested more.\n- second\n", md)

    def test_bad_header_exit_2(self):
        e = Env([], header=["x", "y"])
        self.addCleanup(e.close)
        self.assertEqual(e.run().returncode, 2)


if __name__ == "__main__":
    unittest.main()
