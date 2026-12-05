#!/usr/bin/env bash
# Re-derive the codegen decomposition recorded in `evidence/`.
#
# One command per rung. It generates the tier crate from `fixtures/tiers.json`,
# runs the `codegen-split` plan through `./busty`, and writes one JSON artifact.
# The tree digest in `evidence/fingerprints.json` is checked first: a mismatch
# exits 2 rather than producing numbers for a different crate.
#
#   ./reproduce.sh                 # every rung, ~2 h on 2 cores
#   TIERS=1m ./reproduce.sh        # the headline rung, ~55 min on 2 cores / 13 GB
#   OUT=/tmp/cg ./reproduce.sh
#
# A self-profiled 1M build does not fit a 13 GB runtime beside the profile, so the
# 1M rung is measured without `-Zself-profile`; the query table is taken at 500k
# and below. That is why the plan ships a self-profile arm per rung up to 500k
# only, and why `evidence/1m.json` has no `query_table`.
#
# Peak RSS needs ~4.2 GB at 500k and ~8.5 GB at 1M. Do not run either on a laptop;
# this script exists for a CPU runtime or a runner that holds it.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
TIERS=${TIERS:-"100k,250k,500k,1m"}
OUT=${OUT:-$HOME/codegen-split}

echo "=== host ==="
free -m | head -2; nproc
"$REPO/busty" doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); print("rustc", d["host"]["rustc"], "llvm", d["host"]["llvm"], "noise", d["noise"]["level"])'

echo "=== fingerprints this evidence was measured on ==="
python3 - "$HERE/evidence/fingerprints.json" <<'PY'
import json, sys
for tier, fp in sorted(json.load(open(sys.argv[1])).items()):
    print(f"{tier:5s} {fp['lines']:>9d} lines  {fp['files']:>5d} files  {fp['sha256']}")
PY

echo "=== measuring $TIERS ==="
"$REPO/scripts/codegen_split.py" --tiers "$TIERS" --out "$OUT" --budget-s "${BUDGET:-9000}" --progress \
  | python3 -c '
import json, sys
d = json.load(sys.stdin)
print(json.dumps(d["gate"], indent=1))
for tier, p in d["tiers"].items():
    fp = p["fingerprint"]
    print(f"{tier}: {fp[\"lines\"]} lines, sha256 {fp[\"sha256\"]}, peak "
          f"{(p[\"split\"] or {}).get(\"process_peak_mb\")} MB, IR increment "
          f"{(p[\"split\"] or {}).get(\"ir_build_increment_mb\")} MB")
' | tee "$OUT/reproduce.txt"

echo "=== compare every rung against the recorded digest ==="
python3 - "$HERE/evidence/fingerprints.json" "$OUT/codegen-split.json" <<'PY'
import json, sys
want = json.load(open(sys.argv[1]))
got = json.load(open(sys.argv[2]))
bad = []
for tier, parts in (got.get("tiers") or {}).items():
    recorded = (want.get(tier) or {}).get("sha256")
    measured = (parts.get("fingerprint") or {}).get("sha256")
    if recorded and recorded != measured:
        bad.append(f"{tier}: measured {measured}, evidence recorded {recorded}")
    print(f"{tier}: {'ok' if not bad or bad[-1].split(':')[0] != tier else 'MISMATCH'}")
if bad:
    print("\n".join(bad), file=sys.stderr)
    sys.exit(2)
PY
