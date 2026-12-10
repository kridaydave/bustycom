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
    python3 scripts/test_head_to_head.py -v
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

rc=0
wait "$H" || { echo "the harness lane failed"; rc=1; }
wait "$K" || { echo "the compiler lane failed"; rc=1; }
wait "$N" || { echo "the conformance lane failed"; rc=1; }
exit "$rc"
