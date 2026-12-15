#!/usr/bin/env bash
# Remove one scratch root a job made, without letting the removal become the job's
# verdict.
#
# `rm -rf` on a directory a writer has not finished with still exits 1 with
# `Directory not empty`: the writer recreates an entry between `rm`'s readdir and
# its rmdir. Run 49534863658 did that to `selftest`, whose own report thirty
# seconds earlier was
#
#   833 cases: 764 passed, 69 refused, 0 failed
#
# and whose lane then read red on
#
#   rm: cannot remove '.../busty-tmp-49534863658-1-selftest/conformance-tqb1e2ic':
#   Directory not empty
#
# — the conformance rig's `tempfile.TemporaryDirectory`, caught while a `cargo` or
# `rustc` child it had launched was still writing its dep-info. A writer that is
# still draining finishes in seconds, so this retries; and if the directory is
# still there after the retries it names whose it was and exits 0, because a
# leftover directory on a self-hosted runner is swept by the next run's
# `find -mmin +180` and is not a fact about the tree.
#
# It removes the one path it is given, and only when that path carries the name
# this workflow gives a scratch root.
set -uo pipefail

root=${1:-}
if [ -z "$root" ]; then
  echo "::error::remove_scratch.sh needs a scratch root" >&2
  exit 2
fi
case "$root" in
  */busty-tmp-*|*/busty-target-*) ;;
  *) echo "::error::refusing to remove '$root': not a scratch root this job made" >&2
     exit 2 ;;
esac

attempts=${SCRATCH_REMOVE_ATTEMPTS:-5}
delay=${SCRATCH_REMOVE_DELAY_S:-2}

# The lane's name is in the path — `busty-tmp-<run>-<attempt>-<job>` — so a log
# reader can see which lane walked away from what. A target root carries no lane
# in its name, and the job saying so is the one running this.
lane=
case "$root" in
  */busty-tmp-*)
    lane=$(basename "$root" | sed -n 's/^busty-tmp-[0-9][0-9]*-[0-9][0-9]*-//p') ;;
esac
lane=${lane:-${GITHUB_JOB:-this lane}}

for attempt in $(seq 1 "$attempts"); do
  last=$(rm -rf -- "$root" 2>&1)
  status=$?
  if [ "$status" -eq 0 ] && [ ! -e "$root" ]; then
    if [ "$attempt" -gt 1 ]; then
      echo "removed $root on attempt $attempt of $attempts ($lane)"
    fi
    exit 0
  fi
  if [ -z "$last" ]; then
    last="a writer recreated it after it was removed"
  fi
  if [ "$attempt" -lt "$attempts" ]; then
    sleep "$delay"
  fi
done

echo "::warning title=scratch left behind::$lane left $root behind: it survived $attempts attempts over $((attempts * delay)) s (last: $last). Nothing this job measured is in question; the next run sweeps it once it is 180 minutes old."
echo "leftover scratch from $lane: $root — a leftover directory, not a verdict about the tree"
exit 0
