#!/bin/sh
# Regenerate the artifact and the block, then require the block to re-derive and
# survive its own mutation test. Fingerprints come from the generator, so a
# changed tree is a changed digest in the artifact rather than a moved number.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
"$here/scripts/measure.py" --tiers "${TIERS:-100k,500k}" --text
"$here/scripts/check_render.py" --mutate
