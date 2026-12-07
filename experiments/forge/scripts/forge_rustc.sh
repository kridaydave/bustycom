#!/usr/bin/env bash
# The forge arm's RUSTC: the same rustc the other arm runs, one flag different.
#
# Forge is not a compiler binary. It is a codegen backend — a dylib rustc loads
# with `-Zcodegen-backend=<path>` — plus a cargo wrapper that hands that flag to
# each rustc it spawns. Driving the backend directly is what makes the comparison
# like with like: the front end, the rung, the crate and the sampler are rustc's
# on both arms, so a difference in the peak is a difference the backend made.
#
# Pinned: the plugin's sha256 is checked against experiments/forge/pin.json by
# scripts/forge_measure.py before a run, so a different plugin cannot be measured
# under this name.
#
#   FORGE_HOME       extracted release archive (default ~/.capy/work/forge/v0.1.6)
#   FORGE_TOOLCHAIN  the toolchain the plugin was built against (default 1.99.1)
#   FORGE_PLUGIN     override the plugin path outright
#   FORGE_REAL_RUSTC the rustc to exec (the tests point this at a stand-in)
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../../.." && pwd)

: "${FORGE_HOME:=$HOME/.capy/work/forge/v0.1.6}"
: "${FORGE_TOOLCHAIN:=1.99.1}"
plugin=${FORGE_PLUGIN:-$FORGE_HOME/backend/$FORGE_TOOLCHAIN/librustc_codegen_forge.so}

if [ ! -f "$plugin" ]; then
  echo "forge_rustc: no backend at $plugin — run experiments/forge/scripts/fetch.sh" >&2
  exit 2
fi

real=${FORGE_REAL_RUSTC:-}
if [ -z "$real" ]; then
  real=$(RUSTUP_TOOLCHAIN=$FORGE_TOOLCHAIN rustup which rustc 2>/dev/null || true)
fi
if [ -z "$real" ]; then
  echo "forge_rustc: rustc $FORGE_TOOLCHAIN is not installed — run experiments/forge/scripts/fetch.sh" >&2
  exit 2
fi

# -V and -vV identify the compiler, not a build; rustc answers them before any
# backend is loaded, and the artifact's `compiler` block is meant to name rustc.
export RUSTC_BOOTSTRAP=1
exec "$real" "-Zcodegen-backend=$plugin" "$@"
