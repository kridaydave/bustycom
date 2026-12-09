#!/bin/bash
# Re-take the ladder and the floor decomposition, then check the claim still holds.
#
# ~6 minutes on four cores: four rungs x three arms x (1 warm-up + 3 reps), plus one
# empty-crate compile per arm. Takes the crew's heavy lock when it exists, because a
# ladder measured beside another build is a ladder measured through a noisy host.
#
# The assertions run against the ladder this script just took, not against the
# committed one, and the committed one is then diffed against it: a re-run is a
# different session, and a moved asymptote is a moved claim.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
OUT=${1:-/tmp/floor-ladder}
LOCK=/tmp/capy-heavy.lock
COMMITTED=./experiments/floor-ladder/floor-sweep.json

mkdir -p "$OUT"
run () {
    if [ -e "$LOCK" ]; then
        flock -w 1800 "$LOCK" "$@"
    else
        "$@"
    fi
}

echo "== building bustc (debug and release)"
(cd compiler && cargo build -p busty-driver --bin bustc >/dev/null 2>&1 \
              && cargo build --release -p busty-driver --bin bustc >/dev/null 2>&1)

echo "== ladder: statements 2k/5k/10k/20k, three arms, three reps"
run ./scripts/floor_sweep.py --out "$OUT" --rungs 2k,5k,10k,20k --reps 3 --warmup 1 --text

echo "== floor: one empty crate per arm, decomposed"
: > "$OUT/empty.rs"
for pair in "rustc:rustc" "bustc-release:compiler/target/release/bustc" \
            "bustc-debug:compiler/target/debug/bustc"; do
    label=${pair%%:*}
    compiler=${pair#*:}
    run ./scripts/floor_peak.py --compiler "$compiler" --case "$OUT/empty.rs" \
        --label "$label-empty" --out "$OUT/peak-$label-empty.json" --text
done

echo "== the claim, against the fresh ladder"
FLOOR_ARTIFACT="$OUT/floor-sweep.json" python3 ./scripts/test_floor_math.py -v

echo "== drift against the committed ladder"
python3 ./scripts/floor_drift.py "$OUT/floor-sweep.json" "$COMMITTED"
echo "== artifact: $OUT/floor-sweep.json"
