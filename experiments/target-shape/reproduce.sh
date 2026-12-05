#!/usr/bin/env bash
# Re-derive the streaming front half's numbers from the committed artifact.
#
# The fingerprints are checked **before** anything is measured, and they are the
# whole compilation rather than the tree: the tier's digest, the store's digest,
# the bundle's digest, every arena and row count the front half reports, and a
# row-for-row comparison of the bundle against the store. A drift exits 2 and
# names the field, because a fingerprint that moved means the committed peaks no
# longer describe this tree.
#
# Process peaks move with the host and are printed beside the committed ones,
# never compared. They are the one thing this script cannot re-derive for you.
#
# The 1M rung is measured on the free Colab CPU runtime, not here:
#
#   TIERS=250k ./reproduce.sh                       # the device rung, ~1 min
#   python3 scripts/remote_run.py --session ts1 --tiers 1m --detach
#   python3 scripts/remote_run.py --session ts1 --poll
#   python3 scripts/remote_run.py --session ts1 --fetch    # results/peak-1m.json
#   python3 scripts/measure.py merge --artifacts results/peak.json,results/peak-1m.json
#
# and then this script again to check the merged artifact against the README.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
TIERS=${TIERS:-250k}
REPS=${REPS:-2}
WORK=${WORK:-$HOME/busty-target-shape}
ARTIFACT=${ARTIFACT:-$HERE/results/peak.json}

if [ ! -s "$ARTIFACT" ]; then
  echo "no $ARTIFACT: there is nothing to reproduce against" >&2
  exit 2
fi
case " ${TIERS//,/ } " in
  *"  "*) echo "TIERS resolved to nothing" >&2; exit 2 ;;
esac

echo "=== host ==="
free -m | head -2; nproc
"$REPO/busty" doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); print("rustc", d["host"]["rustc"], "noise", d["noise"]["level"], "claimable", d["noise"]["claimable"])'

echo "=== the fingerprints, before any peak is measured ==="
set +e
python3 "$HERE/scripts/measure.py" verify --artifact "$ARTIFACT" --tiers "$TIERS" \
  --out "$WORK" --text | tee "$WORK.verify.json"
code=$?
set -e
if [ "$code" -ne 0 ]; then
  echo >&2
  echo "FINGERPRINT MISMATCH: the committed rows do not describe this tree:" >&2
  python3 - "$WORK.verify.json" >&2 <<'PY'
import json, sys
try:
    data = json.load(open(sys.argv[1]))
except (OSError, ValueError):
    print("  the check wrote no readable JSON", file=sys.stderr)
    raise SystemExit(0)
for line in data.get("drift") or []:
    print("  " + line, file=sys.stderr)
for line in data.get("fatal") or []:
    print("  " + line, file=sys.stderr)
PY
  exit 2
fi

echo "=== the published block, re-rendered from the artifact, with its mutations ==="
python3 "$HERE/scripts/check_render.py" --artifact "$ARTIFACT" --mutate --text

echo "=== peaks measured now, beside the committed ones (not compared) ==="
python3 "$HERE/scripts/measure.py" run --tiers "$TIERS" --reps "$REPS" \
  --out "$WORK.measured" --host "$(hostname)" --text > "$WORK.measured.json" || true
python3 - "$WORK.measured/peak.json" <<'PY'
import json, sys
try:
    fresh = json.load(open(sys.argv[1]))
except (OSError, ValueError):
    print("the measurement wrote no artifact", file=sys.stderr)
    raise SystemExit(0)
for rung in fresh["summary"]["per_rung"]:
    own = rung.get("stages_mib") or {}
    print("%-5s %9d lines  front %6s MiB  read %6s MiB  composed %6s MiB  batch %6s MiB"
          % (rung["tier"], rung["lines"], own.get("front-stream", "—"),
             own.get("read-pread", "—"), rung["max_over_stages_mib"],
             rung.get("batch_peak_mib", "—")))
PY

echo "=== done: the committed artifact is $ARTIFACT ==="
