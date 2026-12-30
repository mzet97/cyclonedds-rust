#!/usr/bin/env bash
# Performance regression gate: compares criterion baselines.
#
#   check-bench-regression.sh <base> <head> [head2] [tolerance%] [min-abs-ns]
#
# `<base>`, `<head>` and the optional `<head2>` are criterion baseline names
# (saved with `--save-baseline`) or paths to a JSON file exported by
# `critcmp --export`. The default tolerance is DEFAULT_TOLERANCE and the default
# absolute floor is DEFAULT_MIN_ABS_NS.
#
# When a second head baseline is given, the gate compares the LOWER of the two
# head estimates against the base. Base and head are measured back to back on a
# shared runner, so a load spike during the head phase inflates every head
# benchmark at once; load only ever makes a benchmark slower, so the minimum of
# two head measurements is a better estimate of the head than either alone.
#
# A regression needs BOTH a relative worsening above the tolerance AND an
# absolute worsening above the floor: sub-30 ns benchmarks move by 20% between
# runs of identical code, and a purely relative gate would fail on noise.
#
# All baselines must come from the SAME runner: the comparison is relative
# (head/base ratio), so base and head measured on different machines measure
# the hardware difference, not the code difference.
set -euo pipefail

# Defaults. The tolerance comes from the variance measured across consecutive
# runs of the same bench on the same host, the floor from the absolute spread
# of the fastest gated benchmarks (see docs/benchmarks.md). Neither is an
# arbitrary number.
DEFAULT_TOLERANCE="${DEFAULT_TOLERANCE:-15}"
DEFAULT_MIN_ABS_NS="${DEFAULT_MIN_ABS_NS:-5}"

BASE="${1:?usage: check-bench-regression.sh <base> <head> [head2] [tolerance%] [min-abs-ns]}"
HEAD="${2:?usage: check-bench-regression.sh <base> <head> [head2] [tolerance%] [min-abs-ns]}"
THIRD="${3:-}"

# The third argument is the tolerance in the original two-baseline call shape
# and the second head baseline in the new one; a tolerance is always numeric.
if [[ "$THIRD" =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
  HEAD2=""
  TOL="$THIRD"
  MIN_ABS="${4:-$DEFAULT_MIN_ABS_NS}"
else
  HEAD2="$THIRD"
  TOL="${4:-$DEFAULT_TOLERANCE}"
  MIN_ABS="${5:-$DEFAULT_MIN_ABS_NS}"
fi

ROOT="$(git rev-parse --show-toplevel)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
export CARGO_TARGET_DIR="$TARGET_DIR"

if ! command -v critcmp >/dev/null 2>&1; then
  printf '%s\n' 'critcmp not found: cargo install critcmp' >&2
  exit 2
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

resolve() {
  local spec="$1" out="$2"
  case "$spec" in
    *.json)
      cp "$spec" "$out"
      ;;
    *)
      critcmp --target-dir "$TARGET_DIR" --export "$spec" > "$out"
      ;;
  esac
}

resolve "$BASE" "$tmp/base.json"
resolve "$HEAD" "$tmp/head.json"

if [ -n "$HEAD2" ]; then
  resolve "$HEAD2" "$tmp/head2.json"
  python3 "$ROOT/scripts/ci/bench_regression.py" \
    "$tmp/base.json" "$tmp/head.json" "$TOL" "$MIN_ABS" "$tmp/head2.json"
else
  python3 "$ROOT/scripts/ci/bench_regression.py" \
    "$tmp/base.json" "$tmp/head.json" "$TOL" "$MIN_ABS"
fi
