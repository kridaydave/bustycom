#!/bin/sh
# The three lanes of the `selftest` gate, at once, on one runner.
#
# They were three jobs and are now three processes: the wall a fold pays is the
# point of this file, and three jobs were three queues. Each lane appends its own
# log, and the exit status is non-zero if any lane failed — a lane that fails does
# not cancel the other two, so one run shows every failure.
set -u

harness() {
    ./busty selftest --json &&
    python3 scripts/check_compat_claims.py --mutate --text &&
    python3 scripts/test_check_compat_claims.py -v &&
    ./scripts/check_compiler_budget.py --mutate --json &&
    python3 scripts/test_check_compiler_budget.py -v &&
    ./scripts/check_1m_baseline.py --mutate --json &&
    python3 scripts/test_check_1m_baseline.py -v &&
    python3 scripts/test_floor_math.py -v &&
    python3 scripts/test_head_to_head.py -v &&
    python3 scripts/test_check_bar.py -v &&
    python3 scripts/test_pr_memory_comment.py -v
}

compiler() {
    (cd compiler && cargo test) &&
    ./scripts/cargo_plumbing.py --json &&
    ./experiments/syn-cost/scripts/check_render.py --mutate
}

conformance() {
    ./scripts/compiler_slice.py --measure --out slice-stamps.json --json &&
    ./scripts/conformance.py --gate --json > conformance-run.json
}

harness    > lane-harness.log 2>&1 & H=$!
compiler   > lane-compiler.log 2>&1 & K=$!
conformance > lane-conformance.log 2>&1 & N=$!

# Each lane's own exit code, written as the lane is reaped, because a lane can
# end without leaving a line in its log: an unbound variable under `set -u`, a
# kill, or an OOM leaves the log empty or truncated, and "the harness lane
# failed" was then the whole evidence (TBE-381). The file is created before the
# first wait, so a run that stops early leaves the codes it did record rather
# than nothing, and a reader can tell "this lane exited 2" from "this lane never
# reported". It is not a verdict: the verdict is still `rc` below.
: > lane-exit.tsv
rc=0
wait "$H"; h=$?; printf 'harness\t%d\n' "$h" >> lane-exit.tsv
[ "$h" -eq 0 ] || { echo "the harness lane failed"; rc=1; }
wait "$K"; k=$?; printf 'compiler\t%d\n' "$k" >> lane-exit.tsv
[ "$k" -eq 0 ] || { echo "the compiler lane failed"; rc=1; }
wait "$N"; n=$?; printf 'conformance\t%d\n' "$n" >> lane-exit.tsv
[ "$n" -eq 0 ] || { echo "the conformance lane failed"; rc=1; }
exit "$rc"
