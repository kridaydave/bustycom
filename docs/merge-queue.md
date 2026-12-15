# The merge queue: what it needs, and the one call that turns it on

At ~15 open pull requests against a `master` that lands every 2-3 minutes, every landing
makes most of them `mergeable_state: dirty`, and each rebase pays a full re-gate. Measured on
2026-12-13, 03:42Z-11:00Z: **100 push runs of `busty` in 11.5 hours — 90 cancelled, 7 failed,
2 succeeded**, one push run every 6.9 minutes, each landing killing the previous landing's
run before it measured anything. One pull-request-shaped gate is about **1,900
runner-seconds (~32 runner-minutes)** — `build` 50 s, `selftest` 385 s, `memory` 400 s in
parallel, `distance` 70 s, `in-process` ~400 s (two arms, one job, back on every pull
request since 15 Dec) — so the 16 rebase
events the `derived-artifacts` census found across 9 landings in 8.5 hours were roughly
**8.5 runner-hours of pure re-gating** on a four-lane pool that is the throughput ceiling.

GitHub's merge queue removes that: entries batch, one gate covers the batch, and a landing
no longer invalidates the others. **The workflows are ready for it as of #486; the queue is
off, because the rate limit here is a permission and not a file.** This page is the whole
state of that, so nobody has to rediscover it.

## The workflow side is done, and held

`.github/workflows/busty.yml` triggers on `merge_group` and, per job, runs only what the
merge is gated on:

| job | on a `merge_group` entry |
|---|---|
| `build` | yes — `selftest` gates the binary it packages |
| `selftest` | yes — **required check** |
| `memory` | yes — **required check**, at the pull request's `10k` rung |
| `compat`, `codegen`, `benchmark`, `coverage` | no — nightly and dispatch measurement lanes |
| `distance` | no — advisory, and on a pull request it asks for the `heavy` label |
| `in-process` | no — the LLVM arm runs on every pull request and on the nightly; the entry re-checks a head that already read it |
| `memory-ladder-row` | no — `push`-only, as before |

A default pull request asks for four jobs — `build`, `selftest`, `memory` and `in-process` —
and it asks for them at once, after `build`'s 40 s handoff: `selftest` and `memory` both need
that artifact and neither waits for the other. `in-process` (the LLVM backend's arm, 449-793 s
a run and never a required check) left that set on 14 Dec and returned on 15 Dec: it is the
only lane that compiles a **new corpus case** with the second encoder, and `heavy` no longer
travels with a case, so gating it on that label would have landed cases read by one encoder
and not the other. It runs on every pull request, on the nightly and on a dispatch against
master. A landing asks
for `build`, `selftest`, `distance` and `memory-ladder-row`. The measurement lanes run on the
nightly and on a dispatch, because on a landing they spent four runners to publish a record
the next landing cancelled.

`memory` cannot be dropped from an entry: branch protection requires it by name, so a queue
that skipped it would wait on a check that never reports. What it must not do is pay the
nightly ladder, and `TIERS` used to select exactly that for any event that was not
`pull_request` — that expression now names `merge_group` beside `pull_request`, as do the
portable rungs and `WARMUP` (`REPS` no longer narrows: a pull request measures the same
three reps an entry does, because three is what carries the A/A control), and `selftest`
skips its two load-sensitive sampler tests there for the same reason a pull request does.

`harness/tests/test_derived.py`'s `MergeQueueTest` holds all of it: it parses the jobs out
of the workflow and **evaluates each `if`** for the event, so a required check that stops
covering `merge_group` stalls nothing silently, and a lane that starts covering it costs
nothing silently either. `derive.yml` is deliberately not a `merge_group` consumer — the
writer measures a tree somebody landed, and a merge group is not on `master`.

## The permission, and the exact call

Enabling a queue is a branch-protection write, and both the classic endpoint and the ruleset
route require the GitHub App permission **Administration: read and write** ("Repository
administration"). The integration this workstation holds does not have it, so every call
below returns the same refusal, including the read — which is why the body cannot be
composed by sending today's protection back "unchanged" from here:

```
GET    repos/kridaydave/bustycom/branches/master/protection
  403 {"message":"Resource not accessible by integration"}
      documentation_url: https://docs.github.com/rest/branches/branch-protection#get-branch-protection

POST   repos/kridaydave/bustycom/rulesets      {"name": ""}
  403 {"message":"Resource not accessible by integration"}      (same permission, no second door)

PUT    repos/kridaydave/bustycom/pulls/<n>/enqueue
  404 Not Found                                                    (master has no queue)

PATCH  repos/kridaydave/bustycom/branches/master/protection
  403 ...
```

With that permission, the call is one `PATCH`, and the two protection blocks are **read
first and sent back unchanged** — the merge queue is added to the protection, never traded
against it:

```sh
gh api repos/kridaydave/bustycom/branches/master/protection > protection.json
# lift .required_status_checks and .required_pull_request_reviews out of it verbatim
gh api -X PATCH repos/kridaydave/bustycom/branches/master/protection --input - <<'JSON'
{
  "required_status_checks":  { "strict": <as read>, "checks": <as read> },
  "required_pull_request_reviews": <as read>,
  "enforce_admins": <as read>,
  "restrictions": <as read>,
  "allow_force_pushes": <as read>,
  "allow_deletions": <as read>,
  "required_linear_history": <as read>,
  "required_conversation_resolution": <as read>,
  "merge_queue": {
    "merge_method": "SQUASH",
    "grouping_strategy": "ALLGREEN",
    "max_entries_to_build": 5,
    "max_entries_to_merge": 5,
    "min_entries_to_merge": 1,
    "check_response_timeout_minutes": 60
  }
}
JSON
```

`ALLGREEN` is the strictest grouping and the right one here: with the sampler tests out of
the entry, no lane in the required set is flaky by design. `max_entries_to_build` and
`max_entries_to_merge` are 5 because a batch of five amortises one gate over five landings
(~14 runner-minutes for the batch, against ~32 per rebase today). `check_response_timeout_minutes`
is 60 rather than 15 because the wait is for a runner, not for the checks: a pull-request
run's *jobs* total ~1,300-1,600 s but its wall on this pool is 21-27 minutes.

Neither `strict` (require branches to be up to date) nor the queue alone will both be needed:
the queue is what makes a current base unnecessary, so if `strict` is what is turning PRs
`dirty`, the `PATCH` above is also the moment to decide about it — deliberately, and not as
a side effect.

## Verifying it, the one time it matters

The end-to-end check is one real pull request, and it has to be done once:

1. Enqueue an open, green PR (`PUT repos/kridaydave/bustycom/pulls/<n>/enqueue`).
2. Confirm the `merge_group` run appears on the `gh-readonly-queue/master/...` commit with
   check names exactly `build`, `selftest`, `memory` — nothing else.
3. Confirm it merges with **no rebase**: the head sha at merge equals the head sha at
   enqueue.

If checks are missing there, the trigger or a job's `if` regressed; `MergeQueueTest` names
which one. If the entry never starts, the permission or the repository's plan changed, not
the workflow.
