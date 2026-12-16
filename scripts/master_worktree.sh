#!/bin/sh
# The `../master-tree` worktree a pull-request lane builds master's own compiler in.
#
# `refuse-freshness` needs the compiler that is on master *now*, so it adds a
# worktree of `origin/master` beside the checkout and builds `bustc` there. The
# pull-request lanes run on the self-hosted `poopmachine` runners, whose workspace
# survives from job to job, so the directory a previous job left behind made
# `git worktree add` die:
#
#   Preparing worktree (detached HEAD 742301d23)
#   fatal: '../master-tree' already exists
#   ##[error]Process completed with exit code 128.
#
# — exit 128 in 0.3 s, inside the step, before any of the head's code was read, so
# the lane reported a failure while having checked nothing (#1189, on runner1 and
# runner3; every later job on those machines met the same trap). Clearing the
# directory by hand fixes exactly one run.
#
# So the creation is idempotent: whatever the previous job left — a registered
# worktree, an unregistered directory, or a stale registration whose directory is
# gone — is removed first, and the tree is then added detached at the *sha*
# `origin/master` names, which is the commit the reference arm must be built from.
#
# Used by the lane's build step and by its own probe, which calls it twice in one
# job so the second call is proved to survive the first.
set -eu

rm -rf ../master-tree
git worktree remove --force ../master-tree 2>/dev/null || true
git worktree prune

sha=$(git rev-parse origin/master)
git worktree add --detach ../master-tree "$sha" >&2
printf '%s\n' "$sha"
