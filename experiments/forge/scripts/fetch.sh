#!/usr/bin/env bash
# Pin and install Forge: its release archive, its own SHA256SUMS, nothing else.
#
# Their install.sh also installs a rustup toolchain and runs `forge setup`. A
# codegen backend needs neither: rustc loads the dylib with
# `-Zcodegen-backend=<path>`, so this fetches the archive, verifies it against
# the release's own SHA256SUMS.txt *and* the sha in pin.json (a rotated release
# asset then fails here rather than silently measuring a different backend), and
# unpacks it under FORGE_HOME. The toolchain the plugin is built against
# (1.99.1, from pin.json) is installed with a minimal rustup profile if absent.
#
#   ./scripts/fetch.sh                 # ~/.capy/work/forge/v0.1.6
#   FORGE_HOME=/tmp/forge-x ./scripts/fetch.sh
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
exp=$(cd "$here/.." && pwd)
pin=$exp/pin.json
tag=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["release"])' "$pin")
archive=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["archive"])' "$pin")
want=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["archive_sha256"])' "$pin")
plugin=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["plugin_sha256"])' "$pin")
plugin_path=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["plugin"])' "$pin")
toolchain=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["rustc"])' "$pin")

: "${FORGE_HOME:=$HOME/.capy/work/forge/$tag}"
mkdir -p "$FORGE_HOME"

if [ ! -f "$FORGE_HOME/$plugin_path" ]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  base="https://github.com/0xtlt/forge/releases/download/$tag"
  curl -fsSL "$base/$archive" -o "$tmp/$archive"
  curl -fsSL "$base/SHA256SUMS.txt" -o "$tmp/SHA256SUMS.txt"
  ( cd "$tmp" && grep " $archive\$" SHA256SUMS.txt | sha256sum -c - )
  got=$(sha256sum "$tmp/$archive" | cut -d' ' -f1)
  if [ "$got" != "$want" ]; then
    echo "fetch: sha256 is $got, pin.json pins $want" >&2
    exit 2
  fi
  tar xzf "$tmp/$archive" -C "$FORGE_HOME"
fi

got=$(sha256sum "$FORGE_HOME/$plugin_path" | cut -d' ' -f1)
if [ "$got" != "$plugin" ]; then
  echo "fetch: plugin sha256 is $got, pin.json pins $plugin" >&2
  exit 2
fi

if ! rustup toolchain list | grep -q "^$toolchain-"; then
  rustup toolchain install "$toolchain" --profile minimal
fi

python3 - "$pin" "$FORGE_HOME" "$toolchain" <<'PY'
import json, subprocess, sys
pin, home, toolchain = sys.argv[1], sys.argv[2], sys.argv[3]
line = subprocess.run(["rustup", "run", toolchain, "rustc", "-V"], capture_output=True,
                      text=True).stdout.strip()
print(json.dumps({"ok": pin["rustc"] in line, "forge_home": home, "rustc": line,
                  "release": json.load(open(pin))["release"],
                  "plugin": json.load(open(pin))["plugin_sha256"]}, indent=2))
PY
