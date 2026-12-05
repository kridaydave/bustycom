#!/usr/bin/env bash
# Re-run the blanket ladder and check it against the committed artifact and README block.
#
#   ./reproduce.sh                          # the rungs this host can hold (50k, 100k, 250k)
#   RUNG_HOST=colab ./reproduce.sh          # prints the Colab procedure; it cannot run here
#   ./reproduce.sh --check-only             # re-derive artifact.json and the README block
#
# Exit 2 on a fingerprint mismatch: a tree whose digest is not the digest its cell was measured
# on is a different crate, and its numbers are not this directory's numbers. Exit 3 when an arm
# that must compile did not, or when `blx` did not emit exactly one E0119 per concrete impl.

set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORK="${WORK:-$HOME/.capy/work/typeck-blanket}"
RUSTC="${RUSTC:-$HOME/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc}"
RUSTC_VERSION="1.96.1"
ROUNDS="${ROUNDS:-3}"

echo "=== runtime ==="
free -m; nproc; grep -m1 "model name" /proc/cpuinfo

if [ "${1:-}" = "--check-only" ]; then
  python3 "$HERE/scripts/build.py" --cells "$HERE/cells" --out "$HERE" --check
  exit $?
fi

if [ "${RUNG_HOST:-device}" != "device" ]; then
  cat <<'EOF'
The Colab rungs are not runnable from here. On the device:

  python3 experiments/typeck-blanket/scripts/gen_blanket.py --lines 500000 --arm nb  --out $W/trees/500000-nb
  ... (each rung x arm), tar the trees, `colab upload`, extract on the VM at /content/tw,
  upload the harness slice and the two instrument files, then

  colab exec -s <session> --file experiments/typeck-blanket/scripts/colab.py --timeout 3600

and `colab download` each /content/cells/*.json into experiments/typeck-blanket/cells/.
The cells record their own host and runtime, so a reader can see which rung ran where.
EOF
  exit 0
fi

if [ ! -x "$RUSTC" ] || ! "$RUSTC" --version | grep -q "$RUSTC_VERSION"; then
  echo "rustc $RUSTC_VERSION is not at $RUSTC; set RUSTC to a 1.96.1 binary" >&2
  exit 2
fi
"$RUSTC" -Vv | head -1

mkdir -p "$WORK/out"

# fingerprint <tree> <cell-file>: exit 2 unless the tree is the crate that cell was measured on.
fingerprint() {
  local want
  want=$(python3 -c 'import json,sys
a=json.load(open(sys.argv[1]))
for c in a["cells"]:
    if c["cell"] == sys.argv[2]:
        print(c["tree_digest"]); break' "$HERE/artifact.json" "$(basename "$2")")
  if [ -z "$want" ]; then
    echo "no digest recorded for cell $3 in artifact.json: that is not a pass" >&2
    exit 2
  fi
  python3 "$HERE/scripts/fingerprint.py" --tree "$1" --expect "$want" || exit 2
}

python3 "$HERE/scripts/sweep.py" --rungs 50000,100000,150000 --arms nb,bl,blx \
  --rounds "$ROUNDS" --out "$WORK/out" --cells "$WORK/out/committed" --no-trim || exit $?

for cell in "$WORK"/out/committed/*-nt.json; do
  name=$(basename "$cell")
  tree="$WORK/out/trees/$(echo "$name" | sed 's/-nt\.json$//')"
  fingerprint "$tree" "$cell"
done

echo "=== the artifact, re-derived from the fresh cells (written under $WORK/out) ==="
python3 "$HERE/scripts/build.py" --cells "$WORK/out/committed" --out "$WORK/out" || exit $?
echo "=== the committed artifact, re-derived from the committed cells ==="
python3 "$HERE/scripts/build.py" --cells "$HERE/cells" --out "$HERE" --check
