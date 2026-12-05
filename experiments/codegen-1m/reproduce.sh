#!/usr/bin/env bash
# Re-derive the codegen decomposition recorded in `evidence/`.
#
# The tree digest is checked **before** anything is measured: the tiers are
# generated here, hashed, and compared with `evidence/fingerprints.json`, and a
# mismatch exits 2 rather than producing numbers for a different crate. The
# driver then regenerates the same deterministic tree and measures it.
#
#   ./reproduce.sh                 # every rung, ~2 h on 2 cores
#   TIERS=1m ./reproduce.sh        # the headline rung, ~50 min on 2 cores / 13 GB
#   OUT=/tmp/cg ./reproduce.sh
#
# A self-profiled 1M build does not fit a 13 GB runtime beside the profile, so the
# 1M rung is measured without `-Zself-profile`; the query table is taken at 500k
# and below, and the artifact records `query_table.present: false` with the reason.
#
# Peak RSS needs ~2.5 GB at 250k, ~5 GB at 500k and ~9.7 GB at 1M. Do not run 1M
# on a laptop; this script exists for a CPU runtime or a runner that holds it.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=${REPO:-$(cd "$HERE/../.." && pwd)}
TIERS=${TIERS:-"100k,250k,500k,1m"}
OUT=${OUT:-$HOME/codegen-split}
EVIDENCE=$HERE/evidence/fingerprints.json

if [ ! -s "$EVIDENCE" ]; then
  echo "no $EVIDENCE: there is nothing to reproduce against" >&2
  exit 2
fi
case " ${TIERS//,/ } " in
  *"  "*) echo "TIERS resolved to nothing" >&2; exit 2 ;;
esac

echo "=== host ==="
free -m | head -2; nproc
"$REPO/busty" doctor --json | python3 -c 'import json,sys; d=json.load(sys.stdin); print("rustc", d["host"]["rustc"], "llvm", d["host"]["llvm"], "noise", d["noise"]["level"])'

echo "=== generating the rungs and checking their digests, before any measurement ==="
python3 - "$REPO" "$EVIDENCE" "$TIERS" <<'PY'
import json, os, subprocess, sys
repo, evidence, tiers = sys.argv[1], sys.argv[2], sys.argv[3]
sys.path.insert(0, repo)
from harness.core import fixture
want = json.load(open(evidence))
defs = {t["name"]: int(t["lines"]) for t in fixture.definitions(repo)["tiers"]}
bad = []
for token in [t for t in tiers.split(",") if t.strip()]:
    token = token.strip()
    lines = defs.get(token) or (int(token[:-1]) * 1000 if token.endswith("k") and token[:-1].isdigit() else None)
    if not lines:
        print(f"{token}: unknown rung", file=sys.stderr); sys.exit(2)
    dest = fixture.dest(repo, token)
    fixture.generate(repo, None, lines=lines, dest_dir=dest)
    digest = subprocess.run(
        ["bash", "-c", "find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum"],
        cwd=dest, capture_output=True, text=True).stdout.split()[0]
    recorded = (want.get(token) or {}).get("sha256")
    if not recorded:
        print(f"{token}: no recorded digest to check against", file=sys.stderr); sys.exit(2)
    if digest != recorded:
        bad.append(f"{token}: measured {digest}, evidence recorded {recorded}")
    print(f"{token:5s} {lines:>9d} lines  {digest}")
if bad:
    print("\n".join(bad), file=sys.stderr)
    print("the tree is not the one this evidence was measured on", file=sys.stderr)
    sys.exit(2)
PY

echo "=== measuring $TIERS ==="
mkdir -p "$OUT"
"$REPO/scripts/codegen_split.py" --tiers "$TIERS" --out "$OUT" \
  --budget-s "${BUDGET:-9000}" --progress > "$OUT/stdout.json"
python3 - "$OUT/codegen-split.json" <<'PY' | tee "$OUT/reproduce.txt"
import json, sys
d = json.load(open(sys.argv[1]))
print(json.dumps(d["gate"], indent=1))
for tier, parts in (d.get("tiers") or {}).items():
    split = parts.get("split") or {}
    dup = parts.get("duplication") or {}
    print("%-5s %9d lines  peak %8s MB  increment %8s MB  CGU-split share %s%%" % (
        tier, parts["lines"], split.get("process_peak_mb"),
        split.get("ir_build_increment_mb"), dup.get("share_of_cgu16_increment_pct")))
PY

if [ ! -s "$OUT/codegen-split.json" ]; then
  echo "the driver wrote no artifact at $OUT/codegen-split.json" >&2
  exit 2
fi

echo "=== the artifact's own digests, against the evidence ==="
python3 - "$EVIDENCE" "$OUT/codegen-split.json" <<'PY'
import json, sys
want = json.load(open(sys.argv[1]))
got = json.load(open(sys.argv[2]))
bad = []
if not (got.get("tiers") or {}):
    print("the artifact carries no rungs", file=sys.stderr); sys.exit(2)
for tier, parts in got["tiers"].items():
    recorded = (want.get(tier) or {}).get("sha256")
    measured = (parts.get("fingerprint") or {}).get("sha256")
    if recorded != measured:
        bad.append(f"{tier}: measured {measured}, evidence recorded {recorded}")
    print(f"{tier}: {'ok' if recorded == measured else 'MISMATCH'}")
if bad:
    print("\n".join(bad), file=sys.stderr)
    sys.exit(2)
PY
