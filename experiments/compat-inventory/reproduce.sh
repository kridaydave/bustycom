#!/usr/bin/env bash
# Reproduce the blueline compatibility inventory and check it against the
# artifact the documentation is rendered from.
#
# Needs: a Rust toolchain (blueline's rust-toolchain.toml selects it), a C
# compiler (rusqlite is `bundled`), network for the crates.io fetch, and ~2 GB of
# disk under ~/.capy/work/compat-inventory. Takes a few minutes: it compiles the
# locked tree, which is the measurement.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
scratch="${1:-$(mktemp -d)}"
committed="$root/experiments/compat-inventory/results"

python3 "$root/scripts/compat_inventory.py" --out "$scratch" --text
python3 "$root/scripts/compat_inventory.py" --compare "$scratch/inventory.json" --out "$committed" --text
echo "compat inventory: reproducible from the locked tree; artifact is $committed/inventory.json"
