#!/usr/bin/env python3
"""Compare two criterion baselines and fail on regressions.

Input: two JSON files exported by `critcmp --export <baseline>` (or the path of
an already exported, versioned JSON), a tolerance in percent, and an optional
absolute floor in nanoseconds.

Failure rule: for every benchmark present in both baselines, a regression is
reported when the head mean is greater than the base mean times (1 + tol/100)
AND the absolute difference is greater than the floor. The floor exists because
sub-30 ns benchmarks show large relative noise: measured here,
`conversions/bytes1k/to_native_value` moved from 28.2 ns to 23.6 ns between two
runs of identical code (20%), which a purely relative gate would flag. The
absolute difference in that case is 4.6 ns.

A benchmark that exists in the base and disappeared from the head also fails --
a bench that stops running is a gate that stopped measuring.

The comparison is meant to be run between two measurements taken on the SAME
runner (base and head in the same job), never across machines: a versioned
absolute baseline does not survive a runner hardware change.

All gated benchmarks measure time in nanoseconds; the floor assumes that unit.
"""

from __future__ import annotations

import json
import sys

DEFAULT_MIN_ABS_NS = 5.0


def mean_estimate(bench: dict) -> dict:
    return bench["criterion_estimates_v1"]["mean"]


def main() -> int:
    if len(sys.argv) < 4:
        print(
            "usage: bench_regression.py <base.json> <head.json> <tolerance%> "
            "[min-abs-ns]",
            file=sys.stderr,
        )
        return 2

    base_path, head_path, tol_raw = sys.argv[1], sys.argv[2], sys.argv[3]
    tol = float(tol_raw)
    min_abs = float(sys.argv[4]) if len(sys.argv) > 4 else DEFAULT_MIN_ABS_NS

    with open(base_path, encoding="utf-8") as fh:
        base = json.load(fh)
    with open(head_path, encoding="utf-8") as fh:
        head = json.load(fh)

    base_benches = base.get("benchmarks", {})
    head_benches = head.get("benchmarks", {})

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

    for name in sorted(base_benches):
        if name not in head_benches:
            missing.append(name)
            continue

        b = mean_estimate(base_benches[name])
        h = mean_estimate(head_benches[name])
        b_mean = b["point_estimate"]
        h_mean = h["point_estimate"]
        if b_mean <= 0.0:
            print(f"{name}: base mean is not positive ({b_mean})", file=sys.stderr)
            return 2

        ratio = h_mean / b_mean
        delta = h_mean - b_mean
        verdict = "ok"
        if ratio > limit and delta > min_abs:
            verdict = "REGRESSION"
            regressions.append(name)
        elif ratio > limit:
            verdict = "ok (below abs floor)"

        rows.append(
            f"{name:<48} base={b_mean:>12.3f} head={h_mean:>12.3f} "
            f"delta={delta:>+9.3f} ratio={ratio:>6.3f} {verdict}"
        )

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
