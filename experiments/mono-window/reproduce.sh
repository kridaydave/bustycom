#!/usr/bin/env bash
# Renders the tiers, re-runs the arms, and rebuilds the split.
#
#   ./reproduce.sh                  # the device sweep rungs and the 250k tier
#   REPS=1 ./reproduce.sh           # one rep per cell
#   TIERS="250000 500000" ./reproduce.sh   # needs ~5 GB free and ~25 minutes
#
# Every tree is checked against the line count, leaf count and item count its
# twin must match before anything is measured: a twin that is not the same crate
# is not a control. Nothing is copied into the repository until the fresh run has
# been checked against the record, so a run that replaces the artifact it
# compares against can never pass.
#
# The fresh run is compared at the noise the host can hold, not for equality: two
# reps of one arm differ by up to their own spread, so a re-measurement that
# agrees within its rep spread passes and one that moved a window by more than
# that fails. `TIERS` decides which rungs are re-measured and compared; the 1M
# rung is never built on the device, so it is compared only when the caller puts
# it in TIERS and the host can hold it.
#
# The 1M rung's two twin arms are not run here (8.4 GB on a 7.7 GB device); see
# scripts/remote.py, which is how they were measured on the Colab CPU runtime.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
WORK=${WORK:-$HOME/.capy/work/mono-window}
REPS=${REPS:-2}
TIERS=${TIERS:-250000}
export RUSTC_BOOTSTRAP=1
mkdir -p "$WORK"

echo "=== construction sweep: 12k, types, types5 ==="
for rung in 12k types types5; do
  python3 "$HERE/scripts/sweep.py" --rung "$rung" --out "$WORK" --reps "$REPS"
done

echo "=== the floor's own axes: body size and the MIR optimizer, at 12,000 roots ==="
python3 "$HERE/scripts/walk_shape.py" --out "$WORK" --reps "$REPS" --expect-arms 6 || {
  echo "the walk-shape run refused: an arm with no window is a red result, not a zero" >&2
  exit 3
}

for tier in $TIERS; do
  echo "=== tier $tier: three arms ==="
  python3 "$HERE/scripts/tier_probe.py" --lines "$tier" --out "$WORK" --reps "$REPS" || {
    echo "the $tier probe refused: a run is not a measurement if an arm failed" >&2
    exit 3
  }
done

echo "=== the record renders itself ==="
python3 "$HERE/scripts/split.py" --out "$HERE" --check || {
  echo "the committed split.json and README disagree" >&2
  exit 2
}

echo "=== the fresh walk-shape arms against the record, within their own noise ==="
python3 "$HERE/scripts/walk_shape.py" --out "$WORK" --agrees "$HERE/cells-body.json" || {
  echo "the fresh body/optimizer arms do not reproduce the record" >&2
  exit 2
}

echo "=== the fresh run against the record, within its own noise ==="
rungs=$(echo "$TIERS" | tr ' ' ',')
python3 "$HERE/scripts/split.py" --cells "$WORK" --agrees "$HERE/split.json" \
  --rungs "$rungs" || {
  echo "the fresh run does not reproduce the record" >&2
  exit 2
}

echo "=== copying the fresh artifacts in, then re-checking ==="
cp "$WORK"/cells-12k.json "$WORK"/cells-types.json "$WORK"/cells-types5.json \
   "$WORK"/cells-body.json "$HERE/"
for tier in $TIERS; do
  cp "$WORK/cells-tier-$tier.json" "$HERE/"
done
python3 "$HERE/scripts/split.py" --out "$HERE"
python3 "$HERE/scripts/split.py" --out "$HERE" --check
echo "=== the per-item note against its artifacts ==="
python3 "$HERE/scripts/per_item_doc.py" --write
python3 "$HERE/scripts/per_item_doc.py" --check || {
  echo "docs/mono-per-item.md does not re-derive from the artifacts" >&2
  exit 2
}
echo "reproduced"
