#!/usr/bin/env bash
# Re-derive the measured 1M-line rustc peak recorded in this directory.
#
# Needs a CPU runtime with ~12 GB of RAM (the free Colab CPU shape this was
# measured on reports MemTotal 12,975 MB and 2 cores) and ~2 GB of free disk
# for the 1M rlib. It compiles a generated 1,000,000-line crate twice with
# rustc 1.96.1 and reads the peak from wait4(2) ru_maxrss, which is the
# repository's own basis (harness/core/runner.py).
#
# It does not touch the machine you run it on beyond $WORK and the toolchain.
#
#   ./reproduce.sh              # both tiers, every arm, ~25 min on 2 cores
#   TIERS=1000000 ./reproduce.sh   # the 1M tier only
#   WORK=/content/busty1m ./reproduce.sh
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
WORK=${WORK:-$HOME/busty1m}
TIERS=${TIERS:-"750000 1000000"}
RUSTC=$HOME/.cargo/bin/rustc
RUSTC_VERSION="1.96.1"

# The tree digests 02-fixture-fingerprints.log recorded, so a mismatch fails
# here instead of producing numbers for a different crate.
digest_750k=34d1a6a52c2d98fa67454dd650fa6baf2f5f8a3c6b9c1906bc273264ab326456
digest_1m=cc9105bc391c117fd3d42b92220c75a85f1c2c63ce28d88e0892d53d6b37b816

echo "=== runtime ==="
free -m; nproc; grep -m1 "model name" /proc/cpuinfo

if [ ! -x "$RUSTC" ] || ! "$RUSTC" --version | grep -q "$RUSTC_VERSION"; then
  echo "=== installing rustc $RUSTC_VERSION ==="
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup.sh
  sh /tmp/rustup.sh -y --profile minimal --default-toolchain "$RUSTC_VERSION" --no-modify-path
fi
"$RUSTC" -Vv

for tier in $TIERS; do
  echo "=== generating the $tier-line fixture ==="
  python3 "$REPO/scripts/gen_fixture.py" --lines "$tier" --out "$WORK/bench/fixture/$tier"
  got=$(cd "$WORK/bench/fixture/$tier" && find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  case "$tier" in
    750000) want=$digest_750k ;;
    1000000) want=$digest_1m ;;
    *) want="" ;;
  esac
  lines=$(cd "$WORK/bench/fixture/$tier" && find . -name '*.rs' -exec cat {} + | wc -l)
  echo "tier $tier: $lines lines, tree digest $got"
  if [ -n "$want" ] && [ "$got" != "$want" ]; then
    echo "fixture digest $got does not match the recorded $want" >&2
    exit 2
  fi
done

cp "$HERE"/scripts/03_measure.py "$HERE"/scripts/04_rlib.py "$WORK"/
mkdir -p "$WORK/out"

for tier in $TIERS; do
  echo "=== $tier: time_passes, metadata, obj ==="
  TIER=$tier python3 "$WORK/03_measure.py"
done

echo "=== rlib, rep 1 ==="
python3 "$WORK/04_rlib.py" | tee "$WORK/04.log"
echo "=== rlib, rep 2 ==="
python3 "$WORK/04_rlib.py" | tee "$WORK/04b.log"

echo "=== the rlib rows, which is the peak BUST-39 quotes ==="
grep -h '^RESULT' "$WORK"/04.log "$WORK"/04b.log

# ru_maxrss is in kB on Linux; the README's MB column is kB / 1024.
python3 - "$WORK"/04.log "$WORK"/04b.log <<'PY'
import json, re, sys
for path in sys.argv[1:]:
    for line in open(path):
        if not line.startswith("RESULT "):
            continue
        row = json.loads(line[7:])
        print("%-12s %-10s ru_maxrss %10d kB = %8.1f MB  wall %6.2f s  exit %s  artifact %d B"
              % (row["arm"], row["cmd"].split("fixture/")[1].split("/")[0],
                 row["ru_maxrss_kb"], row["ru_maxrss_kb"] / 1024, row["wall_s"],
                 row["exit_code"], row["artifact_bytes"]))
PY
