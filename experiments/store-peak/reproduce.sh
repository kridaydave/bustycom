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
# Exit 2 also covers a measurement that failed on its own terms (no PSS sample, a
# query that resolved nothing, a span outside its file). The verdict in the JSON
# says which of the two it is, and the message below prints that verdict's
# problems under the heading they belong to.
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

explain() {
  python3 - "$1" <<'PY'
import json
import sys

try:
    data = json.load(open(sys.argv[1]))
except (OSError, ValueError):
    print("FAILED: the run wrote no readable peak.json", file=sys.stderr)
    raise SystemExit(0)
problems = (data.get("verdict") or {}).get("problems") or []
mismatches = (data.get("verify") or {}).get("mismatches") or []
drift = [p for p in problems if p in mismatches]
other = [p for p in problems if p not in mismatches]
if drift:
    print("FINGERPRINT MISMATCH: the tree or the ingest moved, so the committed "
          "peaks in peak.json do not describe what this run measured:", file=sys.stderr)
    for line in drift:
        print("  " + line, file=sys.stderr)
if other:
    print("MEASUREMENT FAILED, and it is not a fingerprint problem:", file=sys.stderr)
    for line in other:
        print("  " + line, file=sys.stderr)
PY
}

if [ "$code" -eq 2 ]; then
  echo >&2
  explain "$WORK/peak.json"
elif [ "$code" -eq 3 ]; then
  echo "the wall budget ran out before every row was measured" >&2
fi
exit "$code"
