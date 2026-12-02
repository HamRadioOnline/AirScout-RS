#!/usr/bin/env python3
"""Benchmark report generator: CSV results -> results.md plus one SVG per metric group.

Usage: report.py <results-dir> <out-dir> [--limits <file>]
Python 3 standard library only.
"""
import argparse
import csv
import glob
import math
import os
import statistics
import sys
from xml.sax.saxutils import escape

HEADER = ["protocol_sha256", "metric", "side", "runtime", "case", "level",
          "run", "sample", "value", "unit", "status", "note"]
RUNTIMES = ["net48", "net8", "rust", "rust-1t"]
RUNTIME_LABEL = {"net48": "C# net48", "net8": "C# net8", "rust": "Rust",
                 "rust-1t": "Rust (1 thread)"}
COLORS = {"net48": "#0072B2", "net8": "#56B4E9", "rust": "#D55E00",
          "rust-1t": "#CC79A7"}
EMPTY = "\u2013"
GROUPS = [
    ("compute", "Compute", ["compute"]),
    ("startup", "Startup", ["startup_t1", "startup_ready", "startup_t2"]),
    ("cpu", "CPU", ["cpu_core_pct", "cpu_all_pct"]),
    ("ram", "RAM", ["ram_private_idle", "ram_peak_idle",
                    "ram_private_load", "ram_peak_load"]),
    ("size", "Size", ["size_download", "size_installed", "size_firstrun_data"]),
]
FIXED_LIMITS = [
    "The runs happen in a virtual machine, not on bare metal.",
    "The ADS-B feed is synthetic (replayed), not live traffic.",
    "Station and data were chosen by the author.",
    "The benchmark author is also the author of the port.",
]
WIDTH = 720


class ReportError(Exception):
    pass


def stats(values):
    v = sorted(values)
    if len(v) == 1:
        q1 = q3 = v[0]
    else:
        q = statistics.quantiles(v, n=4, method="inclusive")
        q1, q3 = q[0], q[2]
    return {"median": statistics.median(v), "q1": q1, "q3": q3,
            "min": v[0], "max": v[-1], "n": len(v)}


def sig3(x):
    if x == 0 or not math.isfinite(x):
        return "%g" % x
    decimals = max(0, 2 - int(math.floor(math.log10(abs(x)))))
    return "%.*f" % (decimals, x)


def scale(unit, ref):
    """Return (factor, suffix) to display values of `unit`, chosen from `ref`."""
    r = abs(ref)
    if unit == "ns_per_call":
        if r < 1e3:
            return 1.0, "ns"
        if r < 1e6:
            return 1e-3, "µs"
        return 1e-6, "ms"
    if unit == "ms":
        if r < 1:
            return 1e3, "µs"
        if r >= 1e3:
            return 1e-3, "s"
        return 1.0, "ms"
    if unit == "bytes":
        for f, s in ((1 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")):
            if r >= f:
                return 1.0 / f, s
        return 1.0, "B"
    if unit == "pct":
        return 1.0, "%"
    return 1.0, unit


def fmt(x, unit, ref=None):
    f, s = scale(unit, x if ref is None else ref)
    return "%s %s" % (sig3(x * f), s)


def load(results_dir):
    files = sorted(glob.glob(os.path.join(results_dir, "*.csv")))
    if not files:
        raise ReportError("no *.csv files in %s" % results_dir)
    rows = []
    for path in files:
        with open(path, newline="", encoding="utf-8") as f:
            r = csv.reader(f)
            head = next(r, None)
            if head != HEADER:
                raise ReportError("%s: header mismatch, expected %s"
                                  % (path, ",".join(HEADER)))
            for line in r:
                if not line:
                    continue
                if len(line) != len(HEADER):
                    raise ReportError("%s: bad column count" % path)
                d = dict(zip(HEADER, line))
                if d["runtime"] not in RUNTIMES:
                    raise ReportError("%s: unknown runtime %r (known: %s)"
                                      % (path, d["runtime"], ", ".join(RUNTIMES)))
                if d["note"] == "pilot":
                    continue
                try:
                    d["value"] = float(d["value"])
                except ValueError:
                    raise ReportError("%s: bad value %r" % (path, d["value"]))
                rows.append(d)
    return [os.path.basename(p) for p in files], rows


def protocol_of(rows):
    shas = sorted({r["protocol_sha256"] for r in rows})
    if len(shas) > 1:
        raise ReportError("mixed protocol_sha256 values: %s" % ", ".join(shas))
    return shas[0] if shas else "(no data)"


def collect(rows):
    """{(metric, case, level): {runtime: {'ok': [...], 'total': n, 'replaced': n}}}"""
    cells = {}
    units = {}
    for r in rows:
        key = (r["metric"], r["case"], r["level"])
        c = cells.setdefault(key, {}).setdefault(
            r["runtime"], {"ok": [], "total": 0, "replaced": 0})
        c["total"] += 1
        if r["status"] == "ok":
            c["ok"].append(r["value"])
        else:
            c["replaced"] += 1
        units.setdefault(key, r["unit"])
    return cells, units


def key_sort(key):
    metric, case, level = key
    try:
        lv = int(level)
    except ValueError:
        lv = -1
    return (metric, case, lv, level)


def key_label(key):
    metric, case, level = key
    parts = [metric]
    if case:
        parts.append(case)
    if level:
        parts.append("%s planes" % level)
    return " / ".join(parts)


def cell_stats(s, unit):
    f, suf = scale(unit, s["median"])
    return "%s %s (IQR %s–%s, %s–%s, n=%d)" % (
        sig3(s["median"] * f), suf, sig3(s["q1"] * f), sig3(s["q3"] * f),
        sig3(s["min"] * f), sig3(s["max"] * f), s["n"])


def median_of(c):
    return statistics.median(c["ok"]) if c and c["ok"] else None


def ratio(num, den):
    if num is None or den is None or den == 0:
        return EMPTY
    return "%.2f×" % (num / den)


def md_table(keys, cells, units):
    out = ["| Metric | " + " | ".join(RUNTIMES) + " | replaced ("
           + "/".join(RUNTIMES) + ") | rust vs net48 | rust vs net8 "
           "| rust-1t vs net48 | rust-1t vs net8 |",
           "|" + "---|" * (len(RUNTIMES) + 6)]
    for key in keys:
        c = cells[key]
        unit = units[key]
        rep = "/".join(str(c[rt]["replaced"]) if rt in c else "0"
                       for rt in RUNTIMES)
        m = {rt: median_of(c.get(rt)) for rt in RUNTIMES}
        cols = [key_label(key)]
        cols += [cell_text_ok(c.get(rt), unit) for rt in RUNTIMES]
        cols.append(rep)
        cols += [ratio(m[a], m[b]) for a in ("rust", "rust-1t")
                 for b in ("net48", "net8")]
        out.append("| " + " | ".join(cols) + " |")
    return "\n".join(out)


def cell_text_ok(c, unit):
    if c is None:
        return EMPTY
    if not c["ok"]:
        return "failed %d of %d" % (c["total"], c["total"])
    return cell_stats(stats(c["ok"]), unit)


def svg_chart(title, keys, cells, units):
    left, right, bar_h, gap, block_gap = 90, 150, 16, 4, 18
    plot_w = WIDTH - left - right
    y = 58  # below the legend row (y 26..36)
    body = []
    for key in keys:
        c = cells[key]
        unit = units[key]
        st = {rt: stats(c[rt]["ok"]) for rt in RUNTIMES
              if rt in c and c[rt]["ok"]}
        body.append('<text x="10" y="%d" font-size="12" font-weight="bold" '
                    'fill="#222">%s</text>' % (y, escape(key_label(key))))
        y += 8
        hi = max([s["q3"] for s in st.values()] +
                 [s["median"] for s in st.values()] + [0.0])
        hi = hi * 1.05 if hi > 0 else 1.0
        ref = max([s["median"] for s in st.values()] + [0.0])
        for rt in RUNTIMES:
            if rt not in c:
                continue
            body.append('<text x="%d" y="%d" font-size="11" text-anchor="end" '
                        'fill="#222">%s</text>' % (
                            left - 6, y + bar_h - 4, RUNTIME_LABEL[rt]))
            if rt in st:
                s = st[rt]
                x = lambda v: left + plot_w * v / hi
                body.append('<rect x="%d" y="%d" width="%.1f" height="%d" '
                            'fill="%s"/>' % (left, y, max(x(s["median"]) - left, 1),
                                             bar_h, COLORS[rt]))
                cy = y + bar_h / 2
                body.append('<line x1="%.1f" y1="%.1f" x2="%.1f" y2="%.1f" '
                            'stroke="#000" stroke-width="1.5"/>' % (
                                x(s["q1"]), cy, x(s["q3"]), cy))
                for v in (s["q1"], s["q3"]):
                    body.append('<line x1="%.1f" y1="%.1f" x2="%.1f" y2="%.1f" '
                                'stroke="#000" stroke-width="1.5"/>' % (
                                    x(v), y + 3, x(v), y + bar_h - 3))
                body.append('<text x="%.1f" y="%d" font-size="11" fill="#222">'
                            '%s</text>' % (x(s["q3"]) + 6, y + bar_h - 4,
                                           escape(fmt(s["median"], unit, ref))))
            else:
                body.append('<text x="%d" y="%d" font-size="11" fill="#555">'
                            'failed %d of %d</text>' % (
                                left + 4, y + bar_h - 4, c[rt]["total"],
                                c[rt]["total"]))
            y += bar_h + gap
        y += block_gap
    legend_x = 10
    legend = []
    for rt in RUNTIMES:
        legend.append('<rect x="%d" y="26" width="10" height="10" fill="%s"/>'
                      % (legend_x, COLORS[rt]))
        legend.append('<text x="%d" y="35" font-size="11" fill="#222">%s</text>'
                      % (legend_x + 14, RUNTIME_LABEL[rt]))
        legend_x += 100
    height = y + 24
    note = "Bar = median, whisker = IQR (Q1 to Q3). Lower is better."
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" '
            'viewBox="0 0 %d %d" font-family="system-ui, sans-serif">\n'
            '<rect width="100%%" height="100%%" fill="#ffffff"/>\n'
            '<text x="10" y="18" font-size="14" font-weight="bold" fill="#111">%s</text>\n'
            '%s\n%s\n<text x="10" y="%d" font-size="10" fill="#555">%s</text>\n'
            '</svg>\n') % (WIDTH, height, WIDTH, height, escape(title),
                           "\n".join(legend), "\n".join(body), height - 8,
                           escape(note))


def read_limits(path):
    if not path or not os.path.exists(path):
        return []
    # A top-level bullet ("- " in column 0) starts an item; indented lines that
    # directly follow (continuations, nested bullets) stay part of it with their
    # indentation. A blank line or a heading ends the item.
    out = []
    open_item = False
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip()
            if line.startswith(("- ", "* ")):
                out.append(line[2:].strip())
                open_item = True
            elif open_item and line.startswith(" ") and line.strip():
                out[-1] += "\n" + line
            else:
                open_item = False
    return out


def build(results_dir, out_dir, limits_path):
    files, rows = load(results_dir)
    sha = protocol_of(rows)
    cells, units = collect(rows)
    os.makedirs(out_dir, exist_ok=True)
    md = ["# AirScout benchmark results", "",
          "Protocol sha256: `%s`" % sha, "",
          "Sources: %s" % ", ".join("`%s`" % n for n in files), ""]
    known = {m for _, _, ms in GROUPS for m in ms}
    for gid, gtitle, metrics in GROUPS:
        keys = sorted((k for k in cells if k[0] in metrics), key=key_sort)
        if not keys:
            continue
        md += ["## %s" % gtitle, "",
               "Lower is better for every metric here. Cells show median "
               "(IQR q1–q3, min–max, n). Only runs with status ok enter the "
               "statistics; other runs are counted in the replaced column. "
               "Ratios are median(rust or rust-1t) / median(C# runtime). – means no data for that runtime.", "",
               md_table(keys, cells, units), "",
               "![%s](%s.svg)" % (gtitle, gid), ""]
        with open(os.path.join(out_dir, gid + ".svg"), "w",
                  encoding="utf-8") as f:
            f.write(svg_chart("%s (lower is better)" % gtitle, keys, cells,
                              units))
    other = sorted((k for k in cells if k[0] not in known), key=key_sort)
    if other:
        md += ["## Other", "", md_table(other, cells, units), ""]
    md += ["## Limits", ""]
    for item in FIXED_LIMITS + read_limits(limits_path):
        md.append("- " + item)
    md.append("")
    with open(os.path.join(out_dir, "results.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(md))


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("results_dir")
    p.add_argument("out_dir")
    p.add_argument("--limits", default=None,
                   help="bullet file (default: <out-dir>/limits-notes.md)")
    a = p.parse_args(argv)
    try:
        build(a.results_dir, a.out_dir,
              a.limits or os.path.join(a.out_dir, "limits-notes.md"))
    except ReportError as e:
        print("report.py: %s" % e, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
