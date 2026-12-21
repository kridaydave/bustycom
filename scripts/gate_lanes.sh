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
    ./scripts/check_diagnostics.py --mutate --json &&
    python3 scripts/test_check_diagnostics.py -v &&
    # One subject, one impl: the prelude floor is compiled against by every crate in
    # the field, and two spellings of one impl break them all at once (the fourth
    # trunk break of 21 Dec).
    python3 scripts/check_prelude_mirrors.py --self-test &&
    python3 scripts/check_prelude_mirrors.py --text &&
    python3 scripts/check_compat_claims.py --mutate --text &&
    python3 scripts/test_check_compat_claims.py -v &&
    ./scripts/check_compiler_budget.py --mutate --json &&
    python3 scripts/test_check_compiler_budget.py -v &&
    ./scripts/check_1m_baseline.py --mutate --json &&
    python3 scripts/test_check_1m_baseline.py -v &&
    python3 scripts/test_floor_math.py -v &&
    python3 scripts/test_conformance_promote.py -v &&
    python3 scripts/test_conformance_base.py -v &&
    python3 scripts/test_gate_base.py -v &&
    python3 scripts/stub_body_audit.py --check &&
    python3 scripts/test_stub_body_audit.py -v &&
    python3 scripts/test_head_to_head.py -v &&
    python3 scripts/test_check_bar.py -v &&
    python3 scripts/test_image_budget.py -v &&
    python3 scripts/test_wall_time.py -v &&
    python3 scripts/test_settle_host.py -v &&
    python3 scripts/test_pr_memory_comment.py -v &&
    python3 scripts/test_refuse_freshness.py -v &&
    python3 scripts/test_lane_failure.py -v &&
    python3 scripts/test_tree_distance.py -v &&
    python3 scripts/crate_census.py --mutate &&
    python3 scripts/test_crate_census.py -v
}

# The allocator gate's tool, installed by the lane that runs it.
#
# `vec_string_release` and `vec_of_vec_release` read valgrind's own accounting rather
# than a program's stdout, because a `Vec<String>` whose elements are never released
# prints exactly the bytes rustc prints — and the tests require the tool instead of
# skipping when it is absent, since a check that cannot be required is not a gate.
#
# This was a step in front of the whole gate, and it is 16 s to 37 s of a required
# check's wall on the runs it was measured on (49264564742, 49258325265) for work the
# compiler lane needs and no other lane does. Here it costs the lane, which finishes
# minutes before the corpus, and nothing of the wall.
ensure_valgrind() {
    if command -v valgrind >/dev/null 2>&1; then
        echo "valgrind is already on this runner: $(valgrind --version)"
        return 0
    fi
    # A self-hosted box is a machine, not an image: it may have no passwordless sudo,
    # and `sudo apt-get` then dies with "a terminal is required to read the password",
    # which names neither the tool nor the cause. So the probe comes first and the
    # failure says what to install.
    if ! sudo -n true 2>/dev/null; then
        echo "::error::valgrind is not on this runner and it has no passwordless sudo to install it. This lane needs it: vec_string_release reads valgrind's own accounting rather than a program's stdout, and a check that cannot be required is not a gate. Install valgrind on the box, or give the runner sudo, and re-run."
        return 2
    fi
    # Install from the package lists the image already has, before refreshing anything.
    #
    # A global `apt-get update` fails whenever *any* configured source is unhealthy, and the
    # hosted image carries third-party repositories this lane never needs. On 15 Dec the
    # Microsoft repository answered `403 Forbidden` / "no longer signed", so an update ahead
    # of the install went non-zero and this lane died **before compiling a single crate** —
    # `selftest` red on every pull request, for a reason no tree could fix. `valgrind` is in
    # Ubuntu's own archive, so the refresh was never what this needed.
    if sudo apt-get install -y --no-install-recommends valgrind; then
        command -v valgrind && return 0
    fi
    echo "valgrind was not in this image's package lists; refreshing Ubuntu's sources only"
    # `ubuntu.sources` is the deb822 list the 24.04 image ships. `Dir::Etc::sourceparts=-`
    # is the point of the fallback: it keeps every third-party repository out of this
    # refresh, so a 403 from one of them cannot fail a lane that only wants a Ubuntu package.
    sudo apt-get update -qq \
        -o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources \
        -o Dir::Etc::sourceparts=- || true
    if sudo apt-get install -y --no-install-recommends valgrind; then
        command -v valgrind && return 0
    fi
    echo "::error::valgrind could not be installed on this runner: it was not in the image's package lists and a refresh restricted to Ubuntu's own sources did not produce it. This lane needs it: vec_string_release reads valgrind's own accounting rather than a program's stdout, and a check that cannot be required is not a gate. The valgrind-dependent rows were not checked on this run; install valgrind on the image and re-run."
    return 2
}

compiler() {
    # What this lane is about to judge, said in the log before it judges it. The head, the
    # source digest and the compile wall come from the manifest the `build` job wrote, so a
    # lane that is running a compiler from an older tree names that tree here instead of
    # reading as an ordinary red — and a compile that took a minute where its sibling took
    # six is in the log rather than inferred from two jobs' timings compared by hand.
    python3 scripts/build_manifest.py describe \
        --manifest compiler/target/build-manifest.json --binary debug/bustc \
        || echo "compiler lane: no usable build manifest, so this lane cannot name the tree the bustc it runs is a build of"
    started=$(date +%s)
    rc=0
    ensure_valgrind &&
    (cd compiler && cargo test) &&
    ./scripts/cargo_plumbing.py --json &&
    ./experiments/syn-cost/scripts/check_render.py --mutate || rc=$?
    # This lane's own wall. It is the second half of the pair above: 47 s beside a 5-minute
    # sibling is a warm tree, and the number belongs in the log that failed.
    echo "compiler lane: the four steps above took $(( $(date +%s) - started ))s"
    return "$rc"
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
# A lane that failed says *why* here, in its own words. The exit code alone is the
# lane's name and nothing else, and the test's name, its assertion and the row a gate
# refused all live in logs nothing carried into this summary: two heads in one night
# were diagnosed by reproducing instead of by reading (#1381's 101 only became legible
# when a 47-second build gave the cause away by another route; #1361's never was). The
# reporter is `scripts/lane_failure.py`, capped, and it prints "left nothing to read"
# rather than nothing when a lane died before it wrote — which is itself the evidence.
why() {
    ./scripts/lane_failure.py "$1" --dir . || true
}

wait "$H"; h=$?; printf 'harness\t%d\n' "$h" >> lane-exit.tsv
[ "$h" -eq 0 ] || { echo "the harness lane failed"; why harness; rc=1; }
wait "$K"; k=$?; printf 'compiler\t%d\n' "$k" >> lane-exit.tsv
[ "$k" -eq 0 ] || { echo "the compiler lane failed"; why compiler; rc=1; }
wait "$N"; n=$?; printf 'conformance\t%d\n' "$n" >> lane-exit.tsv
[ "$n" -eq 0 ] || { echo "the conformance lane failed"; why conformance; rc=1; }
exit "$rc"
