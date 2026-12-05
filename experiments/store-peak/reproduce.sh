#!/usr/bin/env bash
# Re-derive the store's process peaks recorded in this directory.
#
# Measures `experiments/flat-store --bin flat_ingest --release --offline`
# (ingest + query, both HIR shapes) at 250k, 500k and 1M lines with the same
# instrument `experiments/store-peak/peak.json` was written with: `ru_maxrss`
# from wait4 and a >= 10 ms tree-PSS sampler, through `harness/core/exec.py`.
#
# Process peaks move with the host, so this compares the *fingerprint* — the
# fixture digest and every byte counter the store reads — and exits 2 if any of
# it moved. A moved fingerprint means the committed peaks no longer belong to
# the tree in `scripts/gen_fixture.py`, and the failure names the field.
#
# Needs the Rust toolchain (stable) and ~25 MB of generated source at 1M. It
# builds only `experiments/flat-store`, never the workspace, and never runs rustc
# at 1M lines.
#
#   ./reproduce.sh                 # both shapes, every rung, 2 reps
#   REPS=1 ./reproduce.sh          # one rep per row
#   TIERS=1m ./reproduce.sh        # the headline rung only
#   WORK=/tmp/busty-store-peak ./reproduce.sh
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
WORK=${WORK:-$HOME/busty-store-peak}
REPS=${REPS:-2}
TIERS=${TIERS:-$(python3 - "$HERE/peak.json" <<'PY'
import json
import sys
print(",".join(json.load(open(sys.argv[1]))["instrument"]["tiers"]))
PY
)}

echo "=== store process peak, tiers $TIERS, $REPS reps, into $WORK ==="
set +e
python3 "$REPO/scripts/store_peak.py" verify \
  --artifact "$HERE/peak.json" --out "$WORK" --tiers "$TIERS" --reps "$REPS" --text
code=$?
set -e

if [ "$code" -eq 2 ]; then
  echo
  echo "FINGERPRINT MISMATCH: the tree or the ingest moved, so the committed" >&2
  echo "peaks in $HERE/peak.json do not describe what this run measured." >&2
  echo "The mismatched fields are named above." >&2
elif [ "$code" -eq 3 ]; then
  echo "the wall budget ran out before every row was measured" >&2
fi
exit "$code"
