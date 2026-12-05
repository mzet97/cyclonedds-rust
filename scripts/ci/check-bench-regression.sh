#!/usr/bin/env bash
# Performance regression gate: compares two criterion baselines.
#
#   check-bench-regression.sh <base> <head> [tolerance%] [min-abs-ns]
#
# `<base>` and `<head>` are criterion baseline names (saved with
# `--save-baseline`) or paths to a JSON file exported by `critcmp --export`.
# The default tolerance is DEFAULT_TOLERANCE and the default absolute floor is
# DEFAULT_MIN_ABS_NS.
#
# A regression needs BOTH a relative worsening above the tolerance AND an
# absolute worsening above the floor: sub-30 ns benchmarks move by 20% between
# runs of identical code, and a purely relative gate would fail on noise.
#
# Both baselines must come from the SAME runner: the comparison is relative
# (head/base ratio), so base and head measured on different machines measure
# the hardware difference, not the code difference.
set -euo pipefail

# Defaults. The tolerance comes from the variance measured across consecutive
# runs of the same bench on the same host, the floor from the absolute spread
# of the fastest gated benchmarks (see docs/benchmarks.md). Neither is an
# arbitrary number.
DEFAULT_TOLERANCE="${DEFAULT_TOLERANCE:-15}"
DEFAULT_MIN_ABS_NS="${DEFAULT_MIN_ABS_NS:-5}"

BASE="${1:?usage: check-bench-regression.sh <base> <head> [tolerance%] [min-abs-ns]}"
HEAD="${2:?usage: check-bench-regression.sh <base> <head> [tolerance%] [min-abs-ns]}"
TOL="${3:-$DEFAULT_TOLERANCE}"
MIN_ABS="${4:-$DEFAULT_MIN_ABS_NS}"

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

python3 "$ROOT/scripts/ci/bench_regression.py" "$tmp/base.json" "$tmp/head.json" "$TOL" "$MIN_ABS"
