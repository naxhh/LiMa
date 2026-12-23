#!/usr/bin/env python3
"""Turns the raw results of scripts/bench.sh into markdown tables for a PR description.

    summary.py --out <results dir> --rounds N --base <label> --head <label>

Tests: python3 -m unittest scripts/bench/test_summary.py

Speed: criterion's median per case, one per round and side. A case is "faster" or "slower" only
when the change (head vs base) is at least SPEED_THRESHOLD in EVERY round, all in the same
direction (so the median change is too). Anything else is "no significant change": on a busy
machine one round can be off by tens of percent, and this keeps that from becoming a verdict.

Memory: one deterministic run per side. The verdict is "more" or "less" when peak heap or the
allocation count moved by at least MEMORY_THRESHOLD AND by at least the absolute floor (so tiny
numbers never flag). Peak RSS is shown for information and never used for the verdict.
"""
import argparse
import json
import re
import statistics
import sys
from pathlib import Path

SPEED_THRESHOLD = 0.05
MEMORY_THRESHOLD = 0.02
PEAK_FLOOR = 64 * 1024  # bytes
ALLOCS_FLOOR = 100  # allocations

NONE = "no significant change"


def change(base, head):
    """Relative change from base to head, None if base is 0."""
    return (head - base) / base if base else None


def speed_verdict(base, head):
    """base, head: one median (ns) per round. Returns (base median, head median, change, verdict)."""
    changes = [change(b, h) for b, h in zip(base, head)]
    base_med, head_med = statistics.median(base), statistics.median(head)
    if not changes or None in changes:
        return base_med, head_med, None, NONE
    overall = statistics.median(changes)
    if all(c >= SPEED_THRESHOLD for c in changes):
        return base_med, head_med, overall, "slower"
    if all(c <= -SPEED_THRESHOLD for c in changes):
        return base_med, head_med, overall, "faster"
    return base_med, head_med, overall, NONE


def memory_verdict(base, head):
    """base, head: dicts with `peak` and `allocs`. Returns (verdict, peak change, allocs change)."""
    flags = []  # (metric, direction)
    changes = {}
    for metric, floor in (("peak", PEAK_FLOOR), ("allocs", ALLOCS_FLOOR)):
        b, h = base[metric], head[metric]
        changes[metric] = change(b, h)
        if abs(h - b) >= floor and (b == 0 or abs(h - b) / b >= MEMORY_THRESHOLD):
            flags.append((metric, "more" if h > b else "less"))
    if not flags:
        verdict = NONE
    elif len({d for _, d in flags}) > 1:
        verdict = "mixed (" + ", ".join(f"{m} {d}" for m, d in flags) + ")"
    else:
        verdict = f"{flags[0][1]} ({', '.join(m for m, _ in flags)})"
    return verdict, changes["peak"], changes["allocs"]


# ---------- reading the raw results ----------


def load_speed(out, rounds):
    """{case id: {"base": [ns per round], "head": [...]}}, from criterion's output folders."""
    results = {}
    for r in range(1, rounds + 1):
        for side in ("base", "head"):
            for bench in sorted(Path(out, "speed", f"r{r}", side).glob("*/new/benchmark.json")):
                case = json.loads(bench.read_text())["full_id"]
                estimates = json.loads(bench.with_name("estimates.json").read_text())
                median = estimates["median"]["point_estimate"]
                results.setdefault(case, {"base": [], "head": []})[side].append(median)
    return results


def load_memory(out):
    """{case id: {"base": {peak, allocs, rss}, "head": {...}}}. rss (KiB) is None if not measured."""
    root = Path(out, "memory")
    ids = {}
    ids_file = root / "ids.tsv"
    if ids_file.exists():
        for line in ids_file.read_text().splitlines():
            n, _, case = line.partition("\t")
            ids[n] = case
    results = {}
    for n, case in ids.items():
        sides = {}
        for side in ("base", "head"):
            run = root / side / f"{n}.out"
            if not run.exists():
                continue
            fields = dict(re.findall(r"(\w+)=(\d+)", run.read_text()))
            rss = None
            time_file = root / side / f"{n}.time"
            if time_file.exists():
                m = re.search(r"Maximum resident set size \(kbytes\): (\d+)", time_file.read_text())
                rss = int(m.group(1)) if m else None
            sides[side] = {"peak": int(fields["peak_bytes"]), "allocs": int(fields["allocs"]), "rss": rss}
        results[case] = sides
    return results


# ---------- formatting ----------


def fmt_time(ns):
    for unit, size in (("s", 1e9), ("ms", 1e6), ("µs", 1e3)):
        if ns >= size:
            return f"{ns / size:.3g} {unit}"
    return f"{ns:.3g} ns"


def fmt_bytes(n):
    for unit, size in (("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)):
        if n >= size:
            return f"{n / size:.1f} {unit}"
    return f"{n} B"


def fmt_change(c):
    return "n/a" if c is None else f"{c * 100:+.1f}%"


def fmt_rss(kib):
    return "n/a" if kib is None else fmt_bytes(kib * 1024)


def table(header, rows):
    lines = ["| " + " | ".join(header) + " |", "|" + "|".join(" --- " for _ in header) + "|"]
    lines += ["| " + " | ".join(row) + " |" for row in rows]
    return "\n".join(lines)


def speed_table(results, rounds):
    rows = []
    for case in sorted(results):
        base, head = results[case]["base"], results[case]["head"]
        if len(base) != rounds or len(head) != rounds:
            rows.append([case, "n/a", "n/a", "n/a", "missing on one side"])
            continue
        b, h, c, verdict = speed_verdict(base, head)
        rows.append([case, fmt_time(b), fmt_time(h), fmt_change(c), verdict])
    return table(["Case", "Base (median)", "Head (median)", "Change", "Verdict"], rows)


def memory_table(results):
    rows = []
    for case in sorted(results):
        sides = results[case]
        if "base" not in sides or "head" not in sides:
            rows.append([case] + ["n/a"] * 8 + ["missing on one side"])
            continue
        b, h = sides["base"], sides["head"]
        verdict, peak_change, allocs_change = memory_verdict(b, h)
        rows.append([
            case,
            fmt_bytes(b["peak"]), fmt_bytes(h["peak"]), fmt_change(peak_change),
            str(b["allocs"]), str(h["allocs"]), fmt_change(allocs_change),
            fmt_rss(b["rss"]), fmt_rss(h["rss"]),
            verdict,
        ])
    header = ["Case", "Peak heap base", "Peak heap head", "Change", "Allocs base", "Allocs head", "Change",
              "Peak RSS base (info)", "Peak RSS head (info)", "Verdict"]
    return table(header, rows)


def report(out, rounds, base, head):
    speed = load_speed(out, rounds)
    memory = load_memory(out)
    parts = [f"Benchmarks: base `{base}` vs head `{head}`.", ""]
    if speed:
        rule = (f"\"faster\"/\"slower\" needs a change of at least {SPEED_THRESHOLD:.0%} in every round, "
                "all in the same direction.")
        if rounds == 1:
            note = "1 round (`--quick`): the verdicts are indicative only. " + rule
        else:
            note = f"{rounds} rounds, base and head alternating. " + rule
        parts += ["### Speed", "", note, "", speed_table(speed, rounds), ""]
    if memory:
        note = (f"One deterministic run per side. \"more\"/\"less\" needs a change of at least "
                f"{MEMORY_THRESHOLD:.0%} and at least {PEAK_FLOOR // 1024} KiB of peak heap or "
                f"{ALLOCS_FLOOR} allocations. Peak RSS is informational.")
        parts += ["### Memory", "", note, "", memory_table(memory), ""]
    return "\n".join(parts)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", required=True)
    ap.add_argument("--rounds", type=int, required=True)
    ap.add_argument("--base", required=True)
    ap.add_argument("--head", required=True)
    args = ap.parse_args()
    print(report(args.out, args.rounds, args.base, args.head))


if __name__ == "__main__":
    sys.exit(main())
