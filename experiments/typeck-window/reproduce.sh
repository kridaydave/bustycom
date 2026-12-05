#!/usr/bin/env bash
# Re-run the whole typeck-window split and check it against the committed artifact.
#
#   ./reproduce.sh                              # the family this host can hold (100k on the device)
#   TIERS="250k 500k 750k 1m" ./reproduce.sh    # the ladder, on a host with ~13 GB
#   ./reproduce.sh --check-only                 # re-derive the artifact from the committed cells
#
# Exit 2 on a fingerprint mismatch: a tree whose digest is not the one the cells
# were measured on is a different crate, and its numbers are not this directory's
# numbers. Exit 3 when a cell's rustc run failed (the cell stays in the artifact
# with its exit code).

set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORK="${WORK:-$HOME/.capy/work/typeck-window}"
RUSTC="${RUSTC:-$HOME/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc}"
RUSTC_VERSION="1.96.1"

echo "=== runtime ==="
free -m; nproc; grep -m1 "model name" /proc/cpuinfo

if [ "${1:-}" = "--check-only" ]; then
  python3 "$HERE/scripts/split.py" --cells "$WORK/out" --out "$HERE" --check
  exit $?
fi

if [ ! -x "$RUSTC" ] || ! "$RUSTC" --version | grep -q "$RUSTC_VERSION"; then
  echo "rustc $RUSTC_VERSION is not at $RUSTC; set RUSTC to a 1.96.1 binary" >&2
  exit 2
fi
"$RUSTC" -Vv | head -1

mkdir -p "$WORK/out"

need_mb() {
  case "$1" in
    50k) echo 900 ;;
    100k) echo 1600 ;;
    250k) echo 2600 ;;
    500k) echo 4800 ;;
    750k) echo 7200 ;;
    1m) echo 9500 ;;
    *) echo 9500 ;;
  esac
}

# fingerprint <tree> <rung>: exit 2 unless the tree is the crate the cell recorded.
fingerprint() {
  local want
  want=$(expected_digest "$2")
  if [ -z "$want" ]; then
    echo "no digest recorded for rung $2 in split.json: that is not a pass" >&2
    exit 2
  fi
  python3 "$HERE/scripts/fingerprint.py" --tree "$1" --expect "$want" || exit 2
}

rung_lines() {
  case "$1" in
    50k) echo 50000 ;;
    100k) echo 100000 ;;
    250k) echo 250000 ;;
    500k) echo 500000 ;;
    750k) echo 750000 ;;
    1m) echo 1000000 ;;
    *) echo "" ;;
  esac
}

expected_digest() {
  python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["fingerprints"].get(sys.argv[2],""))' \
    "$HERE/split.json" "$(rung_lines "$1")"
}

TIERS="${TIERS:-50k 100k}"
for rung in $TIERS; do
  avail=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo)
  want=$(need_mb "$rung")
  if [ "$avail" -lt "$want" ]; then
    echo "rung $rung needs ~${want} MB free and this host has ${avail} MB" >&2
    exit 2
  fi
  if [ "$rung" = "50k" ]; then
    echo "=== the rung below the family, base only ==="
    python3 "$HERE/scripts/sweep.py" --rung "$rung" --out "$WORK/out" --no-trim --suffix=-nt \
      --cells base || exit $?
    fingerprint "$WORK/out/trees/$rung-base" "$rung"
  elif [ "$rung" = "100k" ]; then
    echo "=== the knob family at $rung, allocator trim disabled ==="
    python3 "$HERE/scripts/sweep.py" --rung "$rung" --out "$WORK/out" --no-trim --suffix=-nt || exit $?
    for cell in base pad-k16 ctrl-k16 infer-k16 types-k16 obl-k16 loans; do
      fingerprint "$WORK/out/trees/$rung-$cell" "$rung"
    done
    echo "=== the body axis, at a fixed statement count ==="
    python3 "$HERE/scripts/body_axis.py" --out "$WORK/out" --bodies 2500,5000,10000 \
      --stmts 6 --reps 2 --no-trim || exit $?
  else
    echo "=== the ladder rung $rung, base only ==="
    python3 "$HERE/scripts/sweep.py" --rung "$rung" --out "$WORK/out" --cells base || exit $?
    fingerprint "$WORK/out/trees/$rung-base" "$rung"
  fi
done

echo "=== the split, re-derived from the fresh cells ==="
python3 "$HERE/scripts/split.py" --cells "$WORK/out" --out "$WORK/out" || exit $?
echo "=== and checked against the committed artifact and README ==="
python3 "$HERE/scripts/split.py" --cells "$WORK/out" --out "$HERE" --check
