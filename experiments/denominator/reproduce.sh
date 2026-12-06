#!/usr/bin/env bash
# Re-measure the denominator and hold it against the committed artifact.
#
# Two questions, in this order:
#
#   1. Does the committed artifact still describe this tree? That is the
#      fingerprint — the blueline commit, its `Cargo.lock` sha256, the compiler
#      version, the fixture digests, and each rung's command. It costs nothing
#      and runs even with REBUILD=0.
#   2. Do the peaks still read what they read? That costs two clean blueline
#      builds and five fixture rungs, so it is opt-in through REBUILD=0.
#
# Exit 2 on a fingerprint mismatch, naming the field that moved — never on a
# peak, which moves with the host by design.
#
#   ./reproduce.sh                          # fingerprint + rebuild the device rungs
#   REBUILD=0 ./reproduce.sh                # fingerprint only
#   RUNGS=tier-10k,blueline-dev ./reproduce.sh
#   RUSTC=/path/to/other ./reproduce.sh     # the same plan, another compiler
#
# The host's load is quoted on every run, because `noise.level` decides whether
# a wall clock here means anything: it does not, and nothing here claims one.
set -uo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
MEASURE="$HERE/scripts/measure.py"
ARTIFACT="$HERE/results/denominator.json"
RUNGS=${RUNGS:-tier-10k,tier-50k,tier-100k,tier-250k,blueline-dev,blueline-release}
REBUILD=${REBUILD:-1}
WORK=${WORK:-$HOME/busty-denominator}
NEW=${NEW:-$WORK/reproduce.json}

cd "$REPO" || exit 2
if [ ! -s "$ARTIFACT" ]; then
  echo "no $ARTIFACT: there is nothing to reproduce against" >&2
  exit 2
fi
case " ${RUNGS//,/ } " in
  *"  "*) echo "RUNGS resolved to nothing" >&2; exit 2 ;;
esac

echo "=== host ==="
free -m | head -2
nproc
./busty doctor --compact | python3 -c 'import json,sys; d=json.load(sys.stdin); n=d.get("noise") or {}; print("noise:", n.get("level"), "· claimable wall:", n.get("claimable")); [print(" -", f) for f in (n.get("flags") or [])]'
echo

echo "=== fingerprint (no build) ==="
python3 "$MEASURE" verify --artifact "$ARTIFACT" || exit 2

if [ "$REBUILD" = "0" ]; then
  echo "REBUILD=0: fingerprint checked, peaks not re-measured"
  exit 0
fi

echo
echo "=== build: $RUNGS ==="
python3 "$MEASURE" run --rungs "$RUNGS" --out "$NEW" --work "$WORK" --progress
run_status=$?
if [ $run_status -ne 0 ] && [ $run_status -ne 3 ]; then
  echo "the run failed (exit $run_status): a rung did not build, so there is nothing to compare" >&2
  exit 2
fi
if [ ! -s "$NEW" ]; then
  echo "the run wrote no artifact at $NEW" >&2
  exit 2
fi
if ! python3 -c 'import json,sys; sys.exit(0 if json.load(open(sys.argv[1])).get("rungs") else 1)' "$NEW"; then
  echo "the artifact at $NEW has no rungs: an empty plan is not a pass" >&2
  exit 2
fi

echo
echo "=== committed vs now ==="
python3 "$MEASURE" compare --artifact "$ARTIFACT" --new "$NEW"
status=$?
echo
if [ $status -ne 0 ]; then
  echo "mismatch: the committed peaks no longer belong to this tree" >&2
  exit 2
fi
echo "fingerprints match; peaks above are this host's, not the artifact's"
[ $run_status -eq 3 ] && echo "note: the budget ran out, so a rung was skipped (exit 3)" >&2
exit 0
