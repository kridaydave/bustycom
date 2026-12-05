#!/usr/bin/env bash
# Re-derive the codegen feed's numbers from the committed artifact.
#
# Fingerprints are checked **before** anything is measured: the tier's source
# digest, the bundle's digest, its item/body/statement counts, and the row fold
# the two arms must agree on. A drift exits 2 and names the field.
#
# Process peaks move with the host and are printed beside the committed ones,
# never compared. They are the one thing this script cannot re-derive for you.
#
# 1M is not measured on the device; see scripts/remote_run.py and the README
# for which rungs ran where.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
TIERS=${TIERS:-100k,250k}
REPS=${REPS:-1}
WORK=${WORK:-$HOME/busty-codegen-feed}
ARTIFACT=${ARTIFACT:-$HERE/results/feed.json}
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

echo "=== the published block, re-rendered from the artifact, with its mutations ==="
python3 "$HERE/scripts/check_render.py" --artifact "$ARTIFACT" --mutate --text

echo "=== peaks measured now, beside the committed ones (not compared) ==="
python3 "$HERE/scripts/measure.py" run --tiers "$TIERS" --reps "$REPS" \
  --out "$WORK.measured" --host "$(hostname)" > "$WORK.measured.json" || true
python3 - "$WORK.measured/feed.json" <<'PY'
import json, sys
try:
    fresh = json.load(open(sys.argv[1]))
except (OSError, ValueError):
    print("the measurement wrote no artifact", file=sys.stderr)
    raise SystemExit(0)
for rung in fresh["summary"]["per_rung"]:
    print("%-5s %9d lines  %7d items  floor %6s MiB  feed %6s MiB  batch %6s MiB  batch/feed %.2f"
          % (rung["tier"], rung["lines"], rung["items"], rung["floor1_mib"],
             rung["feed_peak_mib"], rung["batch_peak_mib"], rung["batch_over_feed"]))
PY

echo "=== done: the committed artifact is $ARTIFACT ==="
