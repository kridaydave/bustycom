#!/usr/bin/env bash
# Re-measure the forge page's blocks, in order, on this host.
#
#   1. fetch and verify the pinned release (archive + plugin sha256);
#   2. both arms on every rung this host can hold (500k and 1m do not fit a
#      7.7 GB box — the phase probe is the expensive one);
#   3. the codegen split at 250k, medians of three reps;
#   4. hello scale, for the byte and CPU claims;
#   5. re-derive every published block from the artifacts.
#
# A rung that fails does not stop the rest: the driver records it and exits 2 at
# the end, because a partial run is data and a silent one is not.
#
#   RUNGS=tier-10k,tier-100k ./reproduce.sh
#   REBUILD=0 ./reproduce.sh        # re-derive the page from the committed artifacts only
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
cd "$here"
RUNGS=${RUNGS:-tier-10k,tier-50k,tier-100k,tier-250k}
WORK=${WORK:-$HOME/.capy/work/forge-run}
status=0

if [ "${REBUILD:-1}" != "0" ]; then
  ./scripts/fetch.sh || exit 2
  python3 scripts/forge_measure.py run --rungs "$RUNGS" --merge --work "$WORK" --progress || status=$?
  python3 scripts/phase.py run --tiers 250k --merge --work "$WORK-phases" || status=$?
  python3 scripts/hello.py run --merge || status=$?
fi

python3 scripts/forge_measure.py check --text || status=$?
exit "$status"
