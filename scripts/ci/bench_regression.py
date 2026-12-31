#!/usr/bin/env python3
"""Compare criterion baselines and fail on regressions.

Input: two or three JSON files exported by `critcmp --export <baseline>` (or the
paths of already exported, versioned JSON files), a tolerance in percent, and an
optional absolute floor in nanoseconds.

The comparison uses criterion's **median** estimate and falls back to the mean
when a baseline does not carry one. The median is the statistic a gate should
compare: criterion collects many samples per benchmark, and a burst of
preemption, a page fault or a GC pause moves the mean by tens of percent while
the median barely moves.

When a second head baseline is given, the head estimate is the LOWER of the two.
Base and head are measured back to back on a shared runner, so a load spike
during the head phase inflates every head benchmark at once; load only ever
makes a benchmark slower, so the minimum of two head measurements is a better
estimate than either alone.

Failure rule: for every benchmark present in both baselines, a regression is
reported when the head estimate is greater than the base estimate times
(1 + tol/100) AND the absolute difference is greater than the floor. The floor
exists because sub-30 ns benchmarks show large relative noise: measured here,
`conversions/bytes1k/to_native_value` moved from 28.2 ns to 23.6 ns between two
runs of identical code (20%), which a purely relative gate would flag. The
absolute difference in that case is 4.6 ns.

A benchmark that exists in the base and disappeared from every head baseline
also fails -- a bench that stops running is a gate that stopped measuring.

The comparison is meant to be run between measurements taken on the SAME runner
(base and head in the same job), never across machines: a versioned absolute
baseline does not survive a runner hardware change.

All gated benchmarks measure time in nanoseconds; the floor assumes that unit.
"""

from __future__ import annotations

import json
import sys

DEFAULT_MIN_ABS_NS = 5.0


def central_estimate(bench: dict) -> tuple[str, float]:
    """The estimate the gate compares: criterion's median, else its mean."""
    estimates = bench["criterion_estimates_v1"]
    if "median" in estimates:
        return "median", estimates["median"]["point_estimate"]
    return "mean", estimates["mean"]["point_estimate"]


def main() -> int:
    if len(sys.argv) < 4:
        print(
            "usage: bench_regression.py <base.json> <head.json> <tolerance%> "
            "[min-abs-ns] [head2.json]",
            file=sys.stderr,
        )
        return 2

    base_path, head_path, tol_raw = sys.argv[1], sys.argv[2], sys.argv[3]
    tol = float(tol_raw)
    min_abs = float(sys.argv[4]) if len(sys.argv) > 4 else DEFAULT_MIN_ABS_NS
    head2_path = sys.argv[5] if len(sys.argv) > 5 else None

    with open(base_path, encoding="utf-8") as fh:
        base = json.load(fh)
    with open(head_path, encoding="utf-8") as fh:
        head = json.load(fh)
    head2 = None
    if head2_path:
        with open(head2_path, encoding="utf-8") as fh:
            head2 = json.load(fh)

    base_benches = base.get("benchmarks", {})
    head_benches = head.get("benchmarks", {})
    head2_benches = head2.get("benchmarks", {}) if head2 else {}

    if not base_benches:
        print(f"base has no benchmarks: {base_path}", file=sys.stderr)
        return 2
    if not head_benches:
        print(f"head has no benchmarks: {head_path}", file=sys.stderr)
        return 2

    limit = 1.0 + tol / 100.0
    regressions: list[str] = []
    missing: list[str] = []
    rows: list[str] = []
    statistics: set[str] = set()

    for name in sorted(base_benches):
        b_stat, b_est = central_estimate(base_benches[name])
        statistics.add(b_stat)
        if b_est <= 0.0:
            print(f"{name}: base estimate is not positive ({b_est})", file=sys.stderr)
            return 2

        head_estimates: list[float] = []
        if name in head_benches:
            h_stat, h_est = central_estimate(head_benches[name])
            statistics.add(h_stat)
            head_estimates.append(h_est)
        if name in head2_benches:
            h2_stat, h2_est = central_estimate(head2_benches[name])
            statistics.add(h2_stat)
            head_estimates.append(h2_est)

        if not head_estimates:
            missing.append(name)
            continue

        h_est = min(head_estimates)
        ratio = h_est / b_est
        delta = h_est - b_est
        verdict = "ok"
        if ratio > limit and delta > min_abs:
            verdict = "REGRESSION"
            regressions.append(name)
        elif ratio > limit:
            verdict = "ok (below abs floor)"

        rows.append(
            f"{name:<48} base={b_est:>12.3f} head={h_est:>12.3f} "
            f"delta={delta:>+9.3f} ratio={ratio:>6.3f} {verdict}"
        )

    heads = "min of 2 head baselines" if head2_benches else "single head baseline"
    print(f"statistic: {', '.join(sorted(statistics)) or 'none'} ({heads})")
    print(f"tolerance: {tol:.1f}% and > {min_abs:.1f} ns absolute")
    print("\n".join(rows))

    if missing:
        print("\nbenchmarks missing from head:", file=sys.stderr)
        for name in missing:
            print(f"  {name}", file=sys.stderr)

    if regressions or missing:
        print(
            f"\nFAIL: {len(regressions)} regression(s) above {tol:.1f}% "
            f"and {len(missing)} missing benchmark(s)",
            file=sys.stderr,
        )
        return 1

    print(f"\nOK: no regression across {len(rows)} benchmarks")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
