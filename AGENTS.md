# bustycom — notes for agents

bustycom measures the Rust compiler and the workflows around it. The `busty` CLI is the
tool; humans read `results/report.md`, agents drive `./busty`.

## Rules

- **JSON by default.** Every `busty` command prints one JSON object. `--text` is for humans. `--compact` is one line.
- **Never overwrite history.** Each run is its own directory under `runs/`. Do not edit files inside a finished run.
- **Unattended by design.** Commands never prompt. `run` exits 0 when the plan finished, 3 when the budget ran out,
  2 on bad input (with `{"error": ...}`).
- **Claim discipline.** Read `noise.level` and `can_claim_differences` from the run before quoting a delta.
  A busy host makes unpaired deltas meaningless; interleaved paired deltas survive.
  Never report a difference smaller than `noise_floor_abs`.
- **Failed cases are data.** A run with `counts.failed > 0` still finishes; report which cases failed and why.
- **Compile a corpus case somewhere else.** `bustc conformance/corpus/<category>/<case>.rs` leaves a
  `busty_out.objN/` directory beside the case. It is gitignored, so `git status` stays clean, and the
  next `conformance.py --gate` fails the whole run with `cannot be read as UTF-8 source` — an
  artefact you cannot see from the working tree. Copy the case to `~/.capy/work/tmp` first.

## Where to look

- `scripts/cargo_plumbing.py` — drives `cargo` with `RUSTC=bustc` through a
  dependency, a build script, `OUT_DIR` and `cargo test`, and compares the
  portable scenarios against the toolchain's rustc. `docs/dependency-metadata.md`
  is what those paths do and what they do not.
- `./busty help --json` — every command, flag, default, and exit code.
- `./busty selftest` — the harness checks itself (exit 2 if broken).
- `./scripts/check_derived.py --check|--mutate|--simulate` — the generated-file gate, its own
  self-test, and the two-branch merge simulation that is its acceptance test.
- `./busty plans` — built-in plans; `./busty plan <name>` — full expansion with every case.
- `./scripts/tree_distance.py run --text` — the distance to a *real* dependency tree:
  `fixtures/distance-tree` (21 crates from crates.io) built with `RUSTC` naming bustc, per crate
  compiled or refused with the first wall's `file:line`, and both arms' peak RSS. `docs/tree-distance.md`
  is the reading, the cargo contract it answers, and why an absent ratio is stated rather than guessed.
- `./scripts/crate_census.py run --text` — how many of those 22 crates compile, as a **committed floor**:
  `distance/floor.json` holds `compiled` and the crate names behind it, a crate leaving that list fails the
  `census` lane by name, and only `--write --as-writer` raises it — which the derive writer does from the
  landing's own census artifact, so a raise costs no thread and no second build. `consumable` (crates a compiled dependent
  read the metadata of) is published beside it and is a smaller, different number. `--check` is the branch's
  half and reads no compiler; `--mutate` proves each rule fires.
- `./busty doctor` — host, toolchain, load, available profilers.
- `./scripts/check_bar.py --text` — the 10x bar as an exit code, on the `own` (compiler-process)
  basis. `docs/memory-acceptance-set.md` is *which rows the claim is graded on*: rung, shape, host
  class, basis, and the two rows that are priced from a recorded start below the bar rather than
  licensed to pass. `./scripts/head_to_head.py --bustc <path> --text` is the measurement it reads.
- `./busty stats <run>`, `./busty compare <a> <b>`, `./busty baseline save <run> --as <name>`.
- `./scripts/differential.py --text` — ordinary code against both compilers: `compiler/probe/` is one small
  program per shape, each compiled and run under `bustc` and `rustc`, compared on stdout bytes, exit
  code, first stderr line and valgrind. **Not a gate and not wired into one** — it reports what the
  corpus does not name. `--selfcheck` proves the four rules still fire; `docs/differential-probe.md`.
- The full agent contract: `skills/busty-profile/SKILL.md`.

## Layout

- `compiler/` — the new compiler's workspace: crates, the phase interfaces, and one working slice
  (`fn main() { println!("hello"); }` through `RUSTC=`); `docs/busty-compiler-architecture.md` is
  its design and its per-phase memory budget. `cd compiler && cargo test` runs in the
  compiler lane of the `selftest` gate (`scripts/gate_lanes.sh`) — from `compiler/`, because its `.cargo/config.toml` scopes the proc-macro host's
  `RUSTC_BOOTSTRAP` to that one crate and its `rust-toolchain.toml` pins the rustc whose
  `proc_macro` bridge the host speaks — and `compiler/slice/phase-stamps.json` is the artifact
  `scripts/compiler_slice.py` renders the README's phase-stamp block from. The proc-macro host is
  `compiler/crates/busty-macro-host`; its decision record is `docs/proc-macro-hosting.md`, gated by
  `scripts/macro_host_cost.py` against `compiler/slice/macro-host-cost.json`.
- `conformance/` — the differential rig: `corpus/` is one file per case (stdout, exit code and,
  for a refusal, the code busty must emit), `scoreboard.json` is what a run of them wrote, and
  `floor.json` is the gate (`scripts/conformance.py --gate`). **Adding a case is adding a file
  and nothing else**: the two rungs are minima, no branch may touch the scoreboard or either
  floor (they are written on master only, and a branch's `--gate` reads master's copy through
  `git show`), and the writer
  (the `derive` workflow, `.github/workflows/derive.yml`) raises them, rewrites the scoreboard and re-renders
  the README block on master. `--write` refuses to run without `--as-writer`, and
  `scripts/check_derived.py` fails a branch that changes a generated file without changing its
  generator — see `docs/derived-artifacts.md` for why (20 concurrent landings, 50 of 64
  overlapping pairs sharing a generated file).
- `harness/` — the CLI and its core (exec, stats, store, plan, runner, report).
- `bench/` — rustc inputs: hello, mid, app, workload.
- `runs/` — run history (gitignored), `baselines/` — saved references (gitignored).
- `results/` — the original published report written by `scripts/bench.py` and `scripts/report.py`.
