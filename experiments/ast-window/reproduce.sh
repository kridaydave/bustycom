#!/usr/bin/env bash
# Re-derive the expanded-AST window's composition.
#
# Renders every cell of a rung with this directory's generator, checks each
# tree against the digest the committed artifact recorded (exit 2 on a mismatch,
# before any number is produced), runs the arm on every cell, and re-derives
# split.json from the fresh arms.
#
# Memory: the 100k cells peak under 1.5 GB, the 250k cells under 3 GB, the 500k
# cells under 6 GB, and the nested-expression cells at 500k under 7 GB. This
# machine (poopmachine, 7.7 GB) runs the 100k grid; the 250k and 500k rungs were
# measured on a free Colab CPU runtime (12,975 MB, 2 cores) and their artifacts
# name that host. On a host with less memory than a rung needs, set TIERS to the
# rungs it can hold: every row then says which rungs it came from.
#
#   ./reproduce.sh                          # 100k here, then whatever TIERS holds
#   TIERS="100000" ./reproduce.sh           # what a 7.7 GB box can do
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
WORK=${WORK:-$HOME/ast-window-repro}
TIERS=${TIERS:-"100000 250000 500000"}
RUSTC=${RUSTC:-$HOME/.cargo/bin/rustc}
HOST=$("$REPO"/experiments/ast-window/scripts/hostname.sh)
CELLS=${CELLS:-"base,pad,names-long,names-repeat,names-locals,names-locals-long,attrs-dense,attrs-dense-2,macro-1,macro-3,macro-1-one,macro-3-one,nest-deep,nest-balanced"}

need_mb() {
  case "$1" in
    500000) echo 7000 ;;
    250000) echo 3400 ;;
    100000) echo 1600 ;;
    *) echo 7000 ;;
  esac
}

echo "=== runtime ==="
free -m | head -2; nproc; grep -m1 "model name" /proc/cpuinfo
"$RUSTC" -Vv | head -2

arms_args=()
rep_args=()
for tier in $TIERS; do
  avail=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo)
  want=$(need_mb "$tier")
  if [ "$avail" -lt "$want" ]; then
    echo "tier $tier needs ~${want} MB free and this host has ${avail} MB; skipping it" >&2
    continue
  fi
  echo "=== the $tier grid ==="
  python3 "$HERE/scripts/arms.py" --rung "$tier" --out "$HERE" --work "$WORK" \
    --rustc "$RUSTC" --cells "$CELLS" --timeout 3600
  arms_args+=(--arms "$tier=$HERE/arms-$tier.json")
  if [ "$tier" = "100000" ]; then
    python3 "$HERE/scripts/arms.py" --rung "$tier" --out "$HERE/rep" --work "$WORK" \
      --rustc "$RUSTC" --cells "$CELLS" --timeout 3600
    rep_args+=(--rep "$tier=$HERE/rep/arms-$tier.json")
  fi
done

if [ ${#arms_args[@]} -eq 0 ]; then
  echo "no rung fitted this host; nothing was measured" >&2
  exit 2
fi

echo "=== the fixtures, against the digests the artifacts recorded ==="
python3 "$HERE/scripts/verify_fixtures.py" "${arms_args[@]}" --work "$WORK/verify"

echo "=== the 1M fixture's census (text only: no 1M compile happens here) ==="
python3 "$REPO/scripts/gen_fixture.py" --lines 1000000 --out "$WORK/fixture-1000000" >/dev/null
python3 "$HERE/scripts/census.py" --fixture "$WORK/fixture-1000000" \
  --out "$HERE/census-1000000.json"

echo "=== the split, re-derived from the fresh arms ==="
python3 "$HERE/scripts/split.py" "${arms_args[@]}" "${rep_args[@]}" \
  --anchor "$REPO/experiments/frontend-1m/arms-1000000.json" \
  --census-1m "$HERE/census-1000000.json" --out "$WORK/out"
echo "=== re-checked against the committed artifact ==="
python3 "$HERE/scripts/split.py" "${arms_args[@]}" "${rep_args[@]}" \
  --anchor "$REPO/experiments/frontend-1m/arms-1000000.json" \
  --census-1m "$HERE/census-1000000.json" --out "$HERE" --check \
  || echo "the fresh measurement differs from experiments/ast-window/split.json (expected on a different host; the committed artifact is the record)" >&2
