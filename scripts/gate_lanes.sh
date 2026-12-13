#!/bin/sh
# The three lanes of the `selftest` gate, at once, on one runner.
#
# They were three jobs and are now three processes: the wall a fold pays is the
# point of this file, and three jobs were three queues. Each lane appends its own
# log, and the exit status is non-zero if any lane failed — a lane that fails does
# not cancel the other two, so one run shows every failure.
#
# The conformance lane is itself N processes over one corpus. A shard is a work
# split by category, and it decides one thing: its own cases against master's rows,
# case by case. The floor is decided once, on the union of the shard records — a
# third of a corpus against a minimum the whole corpus set is a number about
# nothing, and a shard that lost a case must not read as three shards that passed.
set -u

# How many shards the corpus is measured in. The corpus is the lane's long pole
# (306 s of a 328 s lane step at 882 cases), the runner has four cores, and this
# job is a queue slot that is already paid for: N processes here cost one slot,
# where N jobs cost N. The per-shard walls this was chosen from are in the PR body.
shards=${BUSTY_CONFORMANCE_SHARDS:-3}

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
    python3 scripts/test_pr_memory_comment.py -v &&
    python3 scripts/test_refuse_freshness.py -v
}

compiler() {
    (cd compiler && cargo test) &&
    ./scripts/cargo_plumbing.py --json &&
    ./experiments/syn-cost/scripts/check_render.py --mutate
}

# What one shard is, said in the log: a run that fails says which slice it failed
# in, and a slice that measured nothing is not a slice that passed.
report_shard() {
    python3 - "$1" <<'PY' || true
import json, sys
try:
    record = json.load(open(sys.argv[1]))
except Exception:
    raise SystemExit(0)
shard = record.get("shard") or {}
totals = record.get("totals") or {}
print("shard %s/%s: %d cases (%s) in %s s — %d passed, %d refused, %d failed"
      % (shard.get("index"), shard.get("count"), totals.get("cases", 0),
         ", ".join(shard.get("categories") or []), record.get("run_s"),
         totals.get("passed", 0), totals.get("refused", 0), totals.get("failed", 0)))
PY
}

conformance() {
    ./scripts/compiler_slice.py --measure --out slice-stamps.json --json || return 1
    i=0
    pids=""
    while [ "$i" -lt "$shards" ]; do
        # `nice`, because the harness lane beside this one holds tests that sample a
        # 1 ms process and read its peak (`test_head_to_head`'s live-stub case clears a
        # 1 MB floor), and a shard that outranks them turns that test into a coin flip:
        # run 49105798314 failed it with three shards and the compiler lane on the same
        # four cores. Nothing here is gated on wall — a case's verdict is the same
        # bytes either way — so the corpus is the work that can yield.
        nice -n 10 ./scripts/conformance.py --gate --shard "$i/$shards" --json \
            > "conformance-shard-$i.json" 2> "conformance-shard-$i.log" &
        pids="$pids $!"
        i=$((i + 1))
    done
    # Every shard is reaped, so a red shard does not hide the others' verdicts: the
    # union below then says what the split as a whole measured, and the lane's exit
    # is red if any shard or the union is.
    code=0
    i=0
    for pid in $pids; do
        if wait "$pid"; then
            echo "shard $i/$shards exited 0"
        else
            echo "shard $i/$shards failed (exit $?); see conformance-shard-$i.log"
            code=1
        fi
        report_shard "conformance-shard-$i.json"
        i=$((i + 1))
    done
    # The union is the gate: it refuses a record that is not a shard, a corpus that
    # lost a case, a case measured twice, and shards that measured different
    # compilers; then it applies the floor and every exemption to the merged rows.
    ./scripts/conformance.py --gate --union conformance-shard-*.json --json > conformance-run.json \
        || code=1
    return "$code"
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
