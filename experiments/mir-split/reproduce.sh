#!/usr/bin/env bash
# Re-derive the MIR-split sweep in this directory.
#
# Renders each rung's crates with the generator (deterministically), checks every
# tree against the digest the committed cells file recorded (exit 2 on a
# mismatch, before any number is produced), runs both shapes at every cell,
# re-probes the flag list, and re-derives split.json from the fresh cells.
#
# The rungs are body-count scales, named for the line tier they sit at. Each
# rung declares the memory it needs (sweep.py RUNG[...]["need_mb"]); a host with
# less available memory refuses to start rather than OOM mid-sweep. The 500k
# rung needs ~4.8 GB and the 1m confirmation ~13 GB, so neither belongs on a
# 7.7 GB device.
#
#   ./reproduce.sh                        # 100k, 250k, 500k
#   RUNGS="100k 250k" ./reproduce.sh      # what a 7.7 GB box can hold
#   REPS=1 ./reproduce.sh                 # one rep per arm (no spread)
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
WORK=${WORK:-$HOME/mir-split}
RUNGS=${RUNGS:-"100k 250k 500k"}
REPS=${REPS:-2}
RUSTC=${RUSTC:-$HOME/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc}
WANT_RUSTC="1.96.1"

echo "=== runtime ==="
free -m | head -2
nproc

if [ ! -x "$RUSTC" ] || ! "$RUSTC" --version | grep -q "$WANT_RUSTC"; then
  echo "need rustc $WANT_RUSTC at $RUSTC" >&2
  exit 2
fi
"$RUSTC" -Vv

mkdir -p "$WORK/out"
rung_args=()

for rung in $RUNGS; do
  echo "=== rung $rung ==="
  expect=()
  if [ -f "$HERE/cells-$rung.json" ]; then
    expect=(--expect-cells "$HERE/cells-$rung.json")
  fi
  python3 "$HERE/scripts/sweep.py" --rung "$rung" --out "$WORK" --reps "$REPS" \
    --rustc "$RUSTC" "${expect[@]}"
  # point the check at the FRESH cells, and copy nothing into the repository
  # until the check has passed: a drifted run must fail before it overwrites
  # the committed artifact, not after (a reproduction that replaces the
  # artifact it compares against can never fail).
  rung_args+=(--rung "$rung=$WORK/cells-$rung.json")
done

echo "=== flags: does any 1.96.1 flag split the window? ==="
FLAG_TREE="$WORK/trees/100k/loan-2500x6"
if [ -d "$FLAG_TREE" ]; then
  python3 "$HERE/scripts/flag_probe.py" --tree "$FLAG_TREE" --items 2500 --stmts 6 \
    --shape loan --out "$WORK/flags" --rustc "$RUSTC"
  # the fresh file, not the committed one: nothing is copied into the
  # repository until the block check has passed
  flag_args=(--flags "$WORK/flags/flags.json")
else
  echo "no 100k rung tree for the flag probe; run RUNGS with 100k in it" >&2
  flag_args=()
fi

echo "=== the tier's own fixture, in both shapes ==="
python3 "$HERE/scripts/tier_probe.py" --lines 250000 --reps "$REPS" --out "$WORK/tier" \
  --rustc "$RUSTC" --expect-digest a44cd17a635f4613d9a6e49a35ad362187775b230c0dcfcc6aa9633431fcfb3d
echo "=== the split, re-derived ==="
tier_args=(--tier-cells "$WORK/tier/cells-tier-250000.json")
echo "=== the published block against the fresh artifact ==="
# --check reads README.md from --out and writes nothing, so it reads the
# committed document against the fresh artifacts
python3 "$HERE/scripts/split.py" "${rung_args[@]}" "${flag_args[@]}" "${tier_args[@]}" \
  --out "$HERE" --check

echo "=== the check passed; the fresh artifacts are the record ==="
for rung in $RUNGS; do
  cp "$WORK/cells-$rung.json" "$HERE/cells-$rung.json"
done
cp "$WORK/tier/cells-tier-250000.json" "$HERE/cells-tier-250k.json"
cp "$WORK/flags/flags.json" "$HERE/flags.json"
python3 "$HERE/scripts/split.py" "${rung_args[@]}" "${flag_args[@]}" "${tier_args[@]}" \
  --out "$HERE" --insert
