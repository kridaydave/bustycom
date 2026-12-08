#!/bin/sh
# Register the repository's merge drivers in this clone's config.
#
# `.gitattributes` can name a driver but cannot define one, so the definition lives
# here and every clone that wants the behaviour runs this once. CI runs it in
# .github/workflows/busty.yml before it checks anything, so the job that proves the
# concurrent-merge simulation does so with the same git configuration a person has
# after running this.
#
#   scripts/install_merge_drivers.sh          # this repository's drivers
#   scripts/install_merge_drivers.sh --print  # what it would set
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
driver="python3 $root/scripts/merge_generated.py %O %A %B"

if [ "${1:-}" = "--print" ]; then
    printf 'git config merge.busty-generated.driver %s\n' "'$driver'"
    exit 0
fi

git config merge.busty-generated.name "a generated artifact: take the side that measured last"
git config merge.busty-generated.driver "$driver"
printf 'merge.busty-generated.driver = %s\n' "$driver"
