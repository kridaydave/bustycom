# Worked commands

All from the repo root. Output is JSON unless `--text`.

    # is the host claimable right now?
    ./busty doctor --json | jq '{can: .can_claim_differences, load: .noise.load.load1, flags: .noise.flags}'

    # smoke: does the harness work at all
    ./busty run --plan quick --budget-s 60 --json | jq -c '{run, status, counts}'

    # flag matrix, 15 minutes max
    ./busty run --plan compile --budget-s 900 --json | jq -c '.groups | keys'

    # just one group
    ./busty run --plan compile --only hello --budget-s 300 --json | jq -c '.counts'

    # raw rows
    ./busty query latest --where group=hello --field variant,wall_ms,out_bytes --text

    # distributions and within-run verdicts against 'default'
    ./busty stats latest --group hello --base default --text

    # snapshot a baseline, then check a later run against it
    ./busty baseline save latest --as main
    ./busty run --plan compile --baseline main --json | jq '.groups.vs_baseline.deltas'

    # two runs, side by side
    ./busty compare 20261202T122321Z-compile 20261202T130000Z-compile --json | jq '.regressions'

    # A/B one command under two conditions, interleaved
    ./busty bench --plan a.json --vs b.json --json | jq '.verdict'

    # compiler phases from a numbers run
    ./busty run --plan numbers --json > /dev/null
    jq '.probes.time_passes.passes[:10]' runs/latest/numbers.json

# Writing a plan that asks a real question

Name the claim first: "release builds are 20% slower after the new feature".
Then the plan must measure that whole path, cold, with the same target dir reset each rep:

    {"name": "release-change", "order": "sequential",
     "defaults": {"reps": 3, "timeout_s": 900},
     "cases": [
       {"group": "release", "variant": "before", "cwd": "bench/app",
        "pre": [["rm", "-rf", "/tmp/t-before"]],
        "env": {"CARGO_TARGET_DIR": "/tmp/t-before"},
        "run": ["cargo", "build", "--release", "--jobs", "4"]},
       {"group": "release", "variant": "after", "cwd": "bench/app",
        "pre": [["rm", "-rf", "/tmp/t-after"]],
        "env": {"CARGO_TARGET_DIR": "/tmp/t-after"},
        "run": ["cargo", "build", "--release", "--jobs", "4"]}]}

Cold builds cannot interleave without sharing a target directory, so they run
sequentially. Interleave A, B, A, B by hand if the host drifts: two runs, each
with `--reps 1`, then `compare`.
