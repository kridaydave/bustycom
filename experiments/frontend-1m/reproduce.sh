#!/usr/bin/env bash
# Re-derive the front-end residency map in this directory.
#
# Renders the three tiers with the repository's own generator, checks each tree
# against the digest recorded here (exit 2 on a mismatch, before any number is
# produced), runs the three arms on every tier, and re-derives map.json from the
# fresh arms.
#
# The 1M arm needs ~9 GB of free memory: its peak is 8.3-8.5 GB. This machine
# (poopmachine) has 7.7 GB and cannot run it; the measurement was made on a free
# Colab CPU runtime (12,975 MB, 2 cores). On a host with less memory than the
# top tier needs, set TIERS to the rungs it can hold -- every row then says which
# rungs it came from.
#
#   ./reproduce.sh                       # 250k, 500k, 1M
#   TIERS="250000 500000" ./reproduce.sh   # what a 7.7 GB box can do
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
WORK=${WORK:-$HOME/f1m-repro}
TIERS=${TIERS:-"250000 500000 1000000"}
RUSTC=${RUSTC:-$HOME/.cargo/bin/rustc}
RUSTC_VERSION="1.96.1"

# The fixture digests the measurement was made on, per rung. A different digest
# is a different crate, and its numbers are not this directory's numbers.
digest_250000=a44cd17a635f4613d9a6e49a35ad362187775b230c0dcfcc6aa9633431fcfb3d
digest_500000=7ce42942089533e923d4b9f934191743a9291c4f88389402387c7d4837cb38c1
digest_1000000=cc9105bc391c117fd3d42b92220c75a85f1c2c63ce28d88e0892d53d6b37b816

# What each rung measured on this host shape: 2,335.2 / 4,476.2 / 8,492.5 MB peak with the
# table on. The guard is the measured peak plus ~10%, not a guess.
need_mb() {
  case "$1" in
    1000000) echo 9500 ;;
    500000) echo 5000 ;;
    250000) echo 2600 ;;
    *) echo 9500 ;;
  esac
}

echo "=== runtime ==="
free -m; nproc; grep -m1 "model name" /proc/cpuinfo

if [ ! -x "$RUSTC" ] || ! "$RUSTC" --version | grep -q "$RUSTC_VERSION"; then
  echo "=== installing rustc $RUSTC_VERSION ==="
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup.sh
  sh /tmp/rustup.sh -y --profile minimal --default-toolchain "$RUSTC_VERSION" --no-modify-path
fi
"$RUSTC" -Vv

mkdir -p "$WORK/trees" "$WORK/out"
arms_args=()

for tier in $TIERS; do
  avail=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo)
  want=$(need_mb "$tier")
  if [ "$avail" -lt "$want" ]; then
    echo "tier $tier needs ~${want} MB free and this host has ${avail} MB" >&2
    echo "set TIERS to the rungs this host can hold; every row then says which rungs it came from" >&2
    exit 2
  fi
  echo "=== generating the $tier-line fixture ==="
  python3 "$REPO/scripts/gen_fixture.py" --lines "$tier" --out "$WORK/trees/$tier" >/dev/null
  got=$("$REPO"/scripts/tree_digest.sh "$WORK/trees/$tier" 2>/dev/null || true)
  eval "want_digest=\${digest_$tier:-}"
  if [ -z "$want_digest" ]; then
    echo "no recorded digest for tier $tier: it is not one of 250000, 500000, 1000000" >&2
    exit 2
  fi
  if [ -z "$got" ]; then
    got=$(cd "$WORK/trees/$tier" && find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  fi
  lines=$(cd "$WORK/trees/$tier" && find . -name '*.rs' -exec cat {} + | wc -l)
  echo "tier $tier: $lines lines, tree digest $got"
  if [ "$got" != "$want_digest" ]; then
    echo "fixture digest $got does not match the recorded $want_digest" >&2
    exit 2
  fi
  python3 "$HERE/scripts/arms.py" --fixture "$WORK/trees/$tier" --lines "$tier" \
    --out "$WORK/out" --rustc "$RUSTC" --expect-digest "$want_digest"
  arms_args+=(--arms "$tier=$WORK/out/arms-$tier.json")
done

# The peak cross-check lives in the committed map, so the same two baseline logs
# have to be passed here as were passed when it was built; without them --check
# reports a difference on a correct artifact.
BASE_LOGS=("$HERE/../1m-baseline/logs/04-1m-rlib-rep1.log" "$HERE/../1m-baseline/logs/04b-1m-rlib-rep2.log")
baseline_args=()
if [ -f "${BASE_LOGS[0]}" ] && [ -f "${BASE_LOGS[1]}" ]; then
  baseline_args=(--baseline-logs "${BASE_LOGS[@]}")
fi

echo "=== the map, re-derived from the fresh arms ==="
python3 "$HERE/scripts/map.py" "${arms_args[@]}" --store "$HERE/store-1m.json" \
  "${baseline_args[@]}" --out "$WORK/out"
# Check the fresh map against the committed artifact, not against itself: the
# run above wrote its own map.json into $WORK/out, so --out must be the
# directory that holds the committed one.
if [ -f "$HERE/map.json" ]; then
  python3 "$HERE/scripts/map.py" "${arms_args[@]}" --store "$HERE/store-1m.json" \
    "${baseline_args[@]}" --out "$HERE" --check || echo "the fresh measurement differs from experiments/frontend-1m/map.json (expected on a different host; the committed artifact is the record)" >&2
fi
echo "=== table ==="
cat "$WORK/out/table.md"
