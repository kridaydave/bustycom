#!/usr/bin/env bash
# Re-derive the composed pipeline's numbers from the committed artifact.
#
# The fingerprints are checked **before** anything is measured, and they are the
# whole compilation rather than the tree: the tier's source digest, the store
# digest against `experiments/target-shape`'s committed row, the bundle digest
# against the same row, a row-for-row verification of the bundle against the
# store, and the per-item object digests against `codegen-feed feed` on the same
# bundle. A drift exits 2 and names the field, because a fingerprint that moved
# means the committed peaks no longer describe this tree.
#
# Process peaks move with the host and are printed beside the committed ones,
# never compared. They are the one thing this script cannot re-derive for you.
#
# The 1M rung is measured on the free Colab CPU runtime, not here:
#
#   TIERS=100k,250k ./reproduce.sh                    # the device rungs
#   python3 scripts/remote_run.py --session pl1 --tiers 250k,1m --detach
#   python3 scripts/remote_run.py --session pl1 --poll
#   python3 scripts/remote_run.py --session pl1 --fetch   # results/pipeline-1m.json
#   python3 scripts/measure.py merge \
#       --artifacts results/pipeline.json,results/pipeline-1m.json
#
# and then this script again to check the merged artifact against the README.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
TIERS=${TIERS:-100k,250k}
REPS=${REPS:-1}
ARMS=${ARMS:-join,join-fresh,join-batch,join-module-batch}
WORK=${WORK:-$HOME/busty-pipeline}
ARTIFACT=${ARTIFACT:-$HERE/results/pipeline.json}
export LLVM_SYS_231_PREFIX=${LLVM_SYS_231_PREFIX:-/usr}

if [ ! -s "$ARTIFACT" ]; then
  echo "no $ARTIFACT: there is nothing to reproduce against" >&2
  exit 2
fi
case " ${TIERS//,/ } " in
  *"  "*) echo "TIERS resolved to nothing" >&2; exit 2 ;;
esac
if [ ! -d /usr/include/llvm-c ]; then
  echo "no /usr/include/llvm-c: point LLVM_SYS_231_PREFIX at an LLVM 23 install" >&2
  exit 2
fi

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

echo "=== the published block, re-rendered, with its mutations ==="
python3 "$HERE/scripts/check_render.py" --artifact "$ARTIFACT" \
  --mutate --mutate-artifact --text

echo "=== peaks measured now, beside the committed ones (not compared) ==="
python3 "$HERE/scripts/measure.py" run --tiers "$TIERS" --reps "$REPS" --arms "$ARMS" \
  --out "$WORK.measured" --host "$(hostname)" > "$WORK.measured.json" || true
python3 - "$WORK.measured/pipeline.json" <<'PY'
import json, sys
try:
    fresh = json.load(open(sys.argv[1]))
except (OSError, ValueError):
    print("the measurement wrote no artifact", file=sys.stderr)
    raise SystemExit(0)
for rung in fresh["summary"]["per_rung"]:
    own = rung["arms"].get("join") or {}
    print("%-5s %s %8d lines  ingest %6s MiB  feed %6s MiB  composed %6s MiB"
          % (rung["tier"], rung["host"], rung["lines"], own.get("ingest_mib"),
             own.get("feed_mib"), own.get("composed_mib")))
PY

echo "=== done: the committed artifact is $ARTIFACT ==="
