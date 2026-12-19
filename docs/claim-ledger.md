# Claim ledger

Every number this repository states in prose, mapped to the artifact behind it. Built by walking
`results/`, `runs/` and CI artifacts — not by re-reading the prose. It covers `results/report.md`,
which since #52 also carries the 27 numbers the old `README.md` published (§2), the flat-store,
flat-bundle and equiv experiment READMEs (§3–§5), the seven experiments added on 2026-12-05 — the four
1M ones, the two front-end windows, the composed shape and the monomorphisation window — plus the 1M
baseline (§6), the programme figures quoted outside them (§7), the defects the audit found (§8), the
reusable commands (§9), then the pages and directories added after that batch: the compatibility inventory
(§10), the compiler architecture and `syn-cost` (§11), the packed HIR node and every row it moved (§12),
and the compiler's first working slice (§13). Every experiment directory in the repository has its own
rows.

**Master at audit time:** `23a4bf1b` (#69, 2026-12-07, the README rewritten in the unslop voice on top of
#59's hello slice, #60's 12-byte HIR node, #58's denominator, #57's architecture page, #56's compatibility
inventory, #55's composed pipeline and #54's re-home) — §10–§12 were audited at the heads their own pages
landed on and re-read here against the committed artifacts; §13 is #59's slice. **Host:** the device `poopmachine`
(`/home/kriday/.capy/worktrees/jam_01M910BAS0WQMEHMGN5JE7X18X/bustycom`).

## How to read this

- **Status.**
  - **measured** — the number is a direct reading of a committed file or a named CI artifact, and
    was re-read during this audit.
  - **extrapolated** — the number is a fit, model, backtest or arithmetic carried to a size that was
    not measured. The row names the model and the largest measured rung.
  - **unverified** — no repository artifact reproduces the number. The row says what artifact
    would.
- **Artifact.** `path@sha` for committed files (sha is the last commit that touched the file);
  `run <id> / <artifact> / <file>` for CI, with the head sha the job ran on.
- **Bases.** The crate's own measurements are `kB / 1024` (MiB): `harness/core/runner.py` converts
  `ru_maxrss` that way, so `results/report.md` "MB" is MiB. The flat-store's byte counters are
  decimal MB (10^6 B), stated in its README. **Every ratio in this ledger is computed in MiB on both
  sides** (decimal MB ÷ 1.048576 is MiB), and each ratio row says so: mixing the bases makes a ratio
  4.86% low, which is larger than the noise the harness refuses to claim.
- **Claims are quoted as worded** so a reader can grep for them.
- **A memory ratio names two compilers.** `rustc 1.96.1` — the graded class's pin in
  `compiler/rust-toolchain.toml`, and the toolchain the record's published rows were taken
  on — is the bar's canonical denominator: every memory ratio is a multiple of its peak.
  `rustc 1.100.1` is what the `--gate` lane runs, and its reading of the same row is
  published **beside** the ratio rather than instead of it. The two are worth up to 15% of
  a ratio at the larger rungs (BUST-857: one binary, one 444k fixture, 9.209x against the
  first and 8.977x against the second), so **a row that names one number has not said
  which compiler it beat**. `scripts/head_to_head.py` measures both in the same rounds
  (`--rustc`, `--rustc-alt`, each recorded with its `-vV` and md5) and
  `scripts/pr_memory_comment.py` prints both with the version on the face of the table's
  header and of every row.

## 1. Harness self-checks

| Check | Command | Result (2026-12-07, `23a4bf1b` unless the row says otherwise) |
|---|---|---|
| `busty` self-test | `./busty selftest --json` | **420 ran, 0 failures, 0 errors, `ok: true`** — the count is CI's: run 47862710240 / job `selftest` 146780762136 at `23a4bf1b`, 2026-12-07 16:08–16:10Z (312 at `19964bb`, 2026-12-05). The local full suite at the same head is not deterministic: green here once (420 ran, 0 failures, 0 errors, 21:54 IST = 16:24Z) and exit 2 twice (21:39 and 21:43 IST = 16:09Z and 16:13Z) on the D-30 lookup (§8), which is why this row cites CI's count |
| Harness unit tests | `python3 -m unittest discover -s harness/tests` | **312 tests, OK (8.4 s)** at `19964bb` (2026-12-05); the suite is inside the 420 checks above at `23a4bf1b` and its own subtotal was not separately re-read this pass. The ten stderr-capture failures recorded at `d37e0be` were the host: their scratch file is hardcoded `/tmp/busty-<pid>-<ns>.{out,err}` and `/tmp` was a full shared tmpfs; with it freed the same suite is green, and CI never went red |
| flat-store tests | `cd experiments/flat-store && cargo test --offline` | **87 passed, 0 failed, 1 ignored**. Needs `TMPDIR` off a full tmpfs: with `/tmp` at 80% the ingest tests die `QuotaExceeded`, which is the host, not the code |
| flat-store 1M synthetic | `cd experiments/flat-store && cargo test --offline --test bytes -- --ignored --nocapture` | `47.0 MB / 246 B per body`, `16.0 MB / 16.8 B per node`, `52.0 MB / 54.5 B per type` |
| Citation paths | `./scripts/check_citations.py --text` | **31 citations, 0 unresolved** (ran here, 2026-12-07, `23a4bf1b`) — every `plans/` or `reports/` path a tracked file cites either exists here or has the drive named within two lines; before #45 nine citations resolved to nothing (17 at `fc866746`) |

`./busty help --json` reports exit codes `0` (plan finished), `2` (bad input), `3` (budget
exhausted) — the README's unattended-contract claim.

## 2. results/report.md

### The numbers the old README published — RD rows, now report-only

These 27 rows were the old `README.md`'s headline numbers. #52 rewrote the README as the project's own
text — the rebuild's case, not a results page — so every number below now lives only in
`results/report.md`, and they are cited to the `results/` artifact rather than to a README that no
longer carries them. All 27 were re-read against `results/` at `1b726a9d`; the full 63-row tables of
`results/report.md` were checked cell by cell against `summary.csv` (RP-1…RP-12 below).

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| RD-1 | `rustc --version` · 20.7 ms | `results/summary.csv@e57ad07`, `driver_startup/rustc_version`, n=20, median 20.668 | measured | `python3 -c "import csv;r=[x for x in csv.DictReader(open('results/summary.csv')) if x['stage']=='driver_startup' and x['variant']=='rustc_version'][0];print(r['n'],r['wall_med_ms'])"` |
| RD-2 | Hello world, default · 60.8 ms | `results/summary.csv@e57ad07`, `hello_compile/default`, n=7, median 60.818 | measured | `python3 -c "import csv;r=[x for x in csv.DictReader(open('results/summary.csv')) if x['stage']=='hello_compile' and x['variant']=='default'][0];print(r['wall_med_ms'])"` |
| RD-3 | Hello world · 4.35 MB binary | same row, `out_bytes_med` 4,354,560 B | measured | same command, column `out_bytes_med` |
| RD-4 | Hello world, stripped · 343 KB binary | `hello_compile/debug2_strip`, 343,064 B (report: 343.06 KB) | measured | `... x['variant']=='debug2_strip' ...` |
| RD-5 | Medium crate, default · 487.5 ms | `mid_compile/default`, n=3, median 487.54 | measured | `... x['stage']=='mid_compile' ...` |
| RD-6 | Medium crate · 1.98 MB rlib | same row, `out_bytes_med` 1,984,246 B | measured | same command |
| RD-7 | `cargo check`, cold · 9.74 s | `cargo_check_cold/check`, 9,738.717 ms | measured | `... x['stage']=='cargo_check_cold' ...` |
| RD-8 | `cargo build`, cold · 13.21 s | `cargo_build_cold/build`, 13,210.807 ms | measured | `... x['stage']=='cargo_build_cold' ...` |
| RD-9 | `cargo build --release`, cold · 30.22 s | `cargo_release_cold/release`, 30,221.067 ms | measured | `... x['stage']=='cargo_release_cold' ...` |
| RD-10 | Incremental build after one comment · 411 ms | `cargo_build_touch/debug`, 411.153 ms | measured | `... x['stage']=='cargo_build_touch' ...` |
| RD-11 | `cargo clippy --all-targets`, warm · 654 ms | `cargo_clippy/clippy`, 654.404 ms | measured | `... x['stage']=='cargo_clippy' ...` |
| RD-12 | `cargo doc --no-deps`, warm · 3.82 s | `cargo_doc/doc`, 3,820.266 ms | measured | `... x['stage']=='cargo_doc' ...` |
| RD-13 | `cargo test --no-run`, warm · 6.41 s | `cargo_test_compile/test`, 6,406.11 ms | measured | `... x['stage']=='cargo_test_compile' ...` |
| RD-14 | 80M-iteration workload, `-O` · 262 ms | `workload_runtime/opt3`, 261.964 ms | measured | `... x['stage']=='workload_runtime' ...` |
| RD-15 | "67 measured groups" | distinct `(stage, variant)` in `results/raw.csv@e57ad07` = 67 | measured | `python3 -c "import csv;print(len({(x['stage'],x['variant']) for x in csv.DictReader(open('results/raw.csv'))}))"` |
| RD-16 | "all 598 `-Z time-passes` records" | `results/phases.json@e57ad07`, `passes` length 598 | measured | `python3 -c "import json;print(len(json.load(open('results/phases.json'))['passes']))"` |
| RD-17 | "778 type layouts" | `results/type-sizes-summary.json@e57ad07`, `type_lines` 778, `file_bytes` 220,897 (= 220.90 KB) | measured | `cat results/type-sizes-summary.json` |
| RD-18 | "354 raw samples" | `results/raw.csv@e57ad07` rows = 354; `results/run-meta.json` `rows` 354 | measured | `wc -l < results/raw.csv` (minus header) |
| RD-19 | Measured on i3-1005G1 (2 cores/4 threads, powersave), rustc 1.97.1, LLVM 22.1.6, Linux 7.2.15 | `results/inventory.json@e57ad07` (`cpu`, `governor`, `toolchain`, `kernel`) | measured | `python3 -c "import json;d=json.load(open('results/inventory.json'));print(d['cpu']['Model name'],d['governor'],d['kernel'])"` |
| RD-20 | `fixtures/tiers.json` names 10k, 100k, 200k, 500k, 1m | `fixtures/tiers.json` (seed 20261203, fanout 8, `ceiling_mb` 5500) | measured | `cat fixtures/tiers.json` |
| RD-21 | "a tenth of every hello and mid peak we have measured (**67.7-206.6 MB**)" | `summary.csv`: min peak over `hello_compile`∪`mid_compile` = **51.695** (`hello_compile/emit_dep_info`), max 206.559 (`mid_compile/debug2`) | measured — **number was wrong; corrected to 51.7-206.6 in this change** | `python3 -c "import csv;print(min(float(x['rss_med_mb']) for x in csv.DictReader(open('results/summary.csv')) if x['stage'] in ('hello_compile','mid_compile')))"` |
| RD-22 | process floor "30.4 MB for `rustc --version`" | `driver_startup/rustc_version`, `rss_med_mb` 30.367 | measured | same command, column `rss_med_mb` |
| RD-23 | floor is "36% of the default hello peak" | 30.367 / 83.492 = 36.4% | measured | arithmetic on RD-3, RD-22 |
| RD-24 | floor is "17% of mid's" | 30.367 / 181.262 = 16.8% | measured | arithmetic on RD-5, RD-22 |
| RD-25 | "10 x the floor is 304 MB" | 303.67 MB | measured | arithmetic |
| RD-26 | "`cargo build --timings` at 308.4 MB, just past 10 x floor" | `cargo_build_timings/debug`, `rss_med_mb` 308.355, n=1 | measured (n=1) | `... x['stage']=='cargo_build_timings' ...` |
| RD-27 | Built-in plans `quick, generated, compile, runtime, cargo, tools, numbers, costs, bench, full` | `./busty plans` at `1b726a9d`: **14** plans — those ten plus `codegen`, `codegen-split`, `costs-10x`, `meta` (`codegen-split` arrived with #26, after the audit that wrote this row as 13) | measured | `./busty plans` |

`results/` artifacts are one run (`run-meta.json`: 2026-11-30, 359.9 s, 354 rows, load at end
12.68/9.75/8.40). The host was busy, so medians are quotable and single deltas under ~10% are not —
which is what `results/report.md` already says.


### `results/report.md`'s own tables

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| RP-1 | Headline table, 8 rows (20.7 ms … 411.2 ms) | `results/key-numbers.json@e57ad07` + `summary.csv` | measured | the RD commands above; `cat results/key-numbers.json` |
| RP-2 | "354 samples" | see RD-18 | measured | see RD-18 |
| RP-3 | Toolchain table, 14 rows (CPU, topology, 3400 MHz, governor, 7,910,680 kB, rustc, LLVM, host, cargo, sysroot, toolchain 653.57 MB, std rlibs 27 / 34.11 MB, 322 triples, 133 CPUs, 278 lint lines, 321 `-Z` lines) | `results/inventory.json@e57ad07` | measured | `python3 -c "import json;d=json.load(open('results/inventory.json'));print(d['toolchain_bytes'],d['sysroot_rlib_count'],d['target_list_count'],d['lint_help_lines'])"` |
| RP-4 | Compiling-hello table, **22 rows × 6 columns** | `summary.csv` `hello_compile` | measured — every cell re-checked against `summary.csv` (median, min, max, CPU, RSS, output bytes) | see §9 `verify-report-tables` |
| RP-5 | Compiling-medium table, **18 rows × 6 columns** | `summary.csv` `mid_compile` | measured — every cell re-checked | §9 |
| RP-6 | "Build wall: 617.6 ms" | `results/phases.json@e57ad07` `wall_ms` 617.562 | measured | `python3 -c "import json;print(json.load(open('results/phases.json'))['wall_ms'])"` |
| RP-7 | "778 type layouts were emitted (220.90 KB)" | see RD-17 | measured | see RD-17 |
| RP-8 | Pass table, **15 rows** (LLVM_passes 149.2 ms/136.7 MB … late_resolve_crate 7.5 ms/73.1 MB) | `phases.json` `passes[]` (`seconds`, `rss_end_mb`) | measured — all 15 rows re-checked | §9 |
| RP-9 | Cargo/clippy/rustdoc/rustfmt table, **19 rows × 6 columns** | `summary.csv` | measured — every cell re-checked | §9 |
| RP-10 | Generated-code runtime table, 4 rows | `summary.csv` `workload_runtime` | measured | §9 |
| RP-11 | "20-package tree" (context for the cold builds) | `results/cargo-timings.json@e57ad07` `package_count_from_tree` 20 | measured | `python3 -c "import json;print(json.load(open('results/cargo-timings.json'))['package_count_from_tree'])"` |
| RP-12 | Caveat "Host load average at start: 5.41" | `inventory.json` `load["1min"]` 5.409 | measured | `python3 -c "import json;print(json.load(open('results/inventory.json'))['load'])"` |

`report.html` is generated from the same data by `scripts/report.py`; no number in it was
independently claimed and no hand edit was found.

## 3. experiments/flat-store/README.md

The claims block is machine-rendered from two artifacts — the real-crate ingest and the tier ingest —
and re-derived by `scripts/check_claims.py`. That check was run at `dbbf70f` against run
**47497980635**, artifact `busty-memory-dbbf70fa1e7ecc79bb39b392d6a9d48841cbf233`, both files:

```bash
gh run download 47497980635 -n busty-memory-dbbf70fa1e7ecc79bb39b392d6a9d48841cbf233 -D /tmp/m
python3 scripts/check_claims.py --artifact /tmp/m/memory/real/real-source.json \
    --tier-artifact /tmp/m/memory/tier/real-source.json
# {"ok": true, "ok_real": true, "ok_tier": true, "tier_gate": "measured", "points": 12, "claims_lines": 33, "failed": []}
```

The block also re-derives from the **committed** fixture `harness/tests/fixtures/claims/real-source.json`,
which is what `harness/tests/test_claims.py` runs on every push — so this row no longer depends on a
downloaded artifact:

```bash
python3 scripts/check_claims.py --artifact harness/tests/fixtures/claims/real-source.json \
    --tier-artifact harness/tests/fixtures/claims/real-source.json   # same result, in-repo
```

Every number inside those markers is byte-for-byte the artifacts' re-derivation, **including a
measured 1,000,000-line tier point** (8,570 files, 25,541,619 source bytes, 4,972,031 HIR nodes,
104,526 bodies). What that does **not** establish is the real-crate row: the largest real crate is
66,034 lines, so that row stays a fit — see FS-6b.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| FS-1 | "cargo test — 87 tests, ~2 s (counted at this head)" | ran here at `2066872`: **87 passed, 1 ignored** (was 73 at `dbbf70f` before #22/#25 added the shape and roundtrip suites) | measured | `cd experiments/flat-store && cargo test --offline` |
| FS-2 | `size_of` table, 14 rows (TyData 24 B … SourceFile 8 B); `BodyData` now **36 B**, span inline (#18) | `tests/bytes.rs` prints them; re-ran here and matched, `BodyData` 36 | measured | `cd experiments/flat-store && cargo test --offline --test bytes -- --nocapture` |
| FS-3 | "body arenas **49.0 MB over 200k bodies = 257 B/body**" (was 47.0 / 246 before #18) | ignored 1M test, re-ran here: 49.0 MB / 257 B per body | measured (synthetic test) | `cargo test --offline --test bytes -- --ignored --nocapture` |
| FS-4 | "HIR arena **16.0 MB over 1M nodes = 16.8 B/node**" | same test: 16.0 MB, 16.8 B/node (16 B row + capacity slack) | measured (synthetic test) | same |
| FS-5 | "type arena + interner **52.0 MB over 1M types = 54.5 B/type**" | same test: 52.0 MB, 54.5 B/type (24 B slot) | measured (synthetic test) | same |
| FS-6 | The fit table's **tier** rows, 4: **74.01 / 74.40 / 94.54 / 94.93 MB** at 1M (was 87.05 / 87.45 / 114.43 / 114.82 before the HIR node was packed, §12; 86.22 / 86.61 / 113.59 / 113.98 at `8ef61c4`, before #18 gave each body its own span) | `real-source.json` of run 47497980635: `verdict.fits`, `total_mb`; the 1M tier point is `points[label=1m]` | **measured** at 1,000,000 lines (`tier_gate: "measured"`, 4,972,031 HIR nodes over 8,570 files) | `python3 -c "import json;d=json.load(open('/tmp/m/memory/real/real-source.json'));[print(s['shape'],s['basis'],s['total_mb']) for k in ('real','tier') for s in d['verdict']['fits'][k]]"` |
| FS-6b | The fit table's **real-crate** rows, 4: **44.25 / 44.64 / 54.91 / 55.30 MB** at 1M (was 43.99 / 44.38 / 54.65 / 55.04) | same artifact, `verdict.fits.real` | **extrapolated 15.1×** from the largest rung (`regex-automata-0.4.19`, 66,034 lines); the README labels the row "extrapolated 15.1x" and prints the backtest (+26.11% through the origin) | same command, `fits['real']` |
| FS-7 | "0.01 + 3.41 + 28.39 + 2.99 + 0.13 + 4.94 + 1.41 = 41.28, + 2.96 metadata = **44.25 MB**" | same artifact, `per_arena_mb` of real/scaled/model | measured (arithmetic on the artifact) | python one-liner summing `per_arena_mb` |
| FS-8 | "the scaled HIR arena drives 64% of it" | `verdict.fits.real[scaled/model].drives_share` = 0.6417 | measured (arithmetic) | same artifact, `drives_share` |
| FS-9 | "tier's seven rows at 1,000,000 lines are measured … sum to 71.06 before metadata" (0.07 + 9.13 + 39.14 + 3.41 + 0.00 + 14.00 + 5.31) — was 84.10 / 52.18 before §12 | same artifact, tier/scaled, `per_arena_mb` | measured (arithmetic on the measured point) | same artifact, `per_arena_mb` |
| FS-10 | "39.14 MB committed against 39.14 MB live measured at that rung … slack 0.0% at 10k, 100k, 500k, 1m" | `hir_slack_pct` 0.00 at all four rungs; `hir_len_bytes == hir_capacity_bytes` 59,664,372 at 1M (was 52.18 / 79,552,496 before §12) | measured | same artifact, `verdict.hir_slack.points[]` |
| FS-11 | "Types: 12,204–123,339 declared types per MLOC (median 72,108; pooled 33,171) at 76.5–92.9 B per declared type (median 89.2; pooled 90.1)" | `real-source.json` points (`store.types`, `type_arena_bytes`) over the 8 real crates | measured over 8 crates; the pooled pair is a fit | §9 `types-per-mloc` |
| FS-12 | "The pooled pair multiplies to 2.99 MB at 1M lines" | 33,171/MLOC × 90.1 B = 2.99 MB | extrapolated (fit product) | arithmetic |
| FS-13 | "under the 96 MB the budget model assumed for its 3M monomorphised types" | 3M × 32 B = 96 MB — a model assumption, not a measurement | extrapolated (model) | arithmetic |
| FS-14 | metadata model basis "48 B index row over a 1–3 KB on-disk item gives 0.99–2.96 MB" | artifact `metadata.bases.model` (`index_mb` [0.99, 2.96]) | extrapolated (model) | same artifact, `metadata.bases` |
| FS-15 | "the measured on-disk **904 B/item** gives **3.36 MB**, 5.3% of libcore's 63.2 MB" | artifact `metadata.measured_on_disk` — 6 `.rmeta` files, `bytes_per_item_on_disk` 903.95, `index_mb` 3.36, `resident_fraction` 0.0531 | measured (6 crates) + arithmetic | same |
| FS-16 | "`MB` is 10^6 bytes, the unit BUST-11's 63.2 MB `libcore.rmeta` is in" | no in-repo artifact; BUST-11 (`reports/i1-type-index.md`, Busting Bro drive) | unverified in repo — verified by `-Zprint-type-sizes` / `du` on libcore in BUST-11 | would need the BUST-11 measurement committed, or `ls -l $(rustc --print sysroot)/lib/rustlib/*/lib/libcore-*.rmeta` |
| FS-17 | "distinct monomorphised types run ~22 per 1,000 lines, so the global type index is **~15–29 MB at 1M lines**", "176,855 lines, six crates", "~194 MB index model" | BUST-11, external to the repo | unverified in repo | re-run `-Zprint-type-sizes` over the same six crates and commit the CSV |
| FS-18 | "The budget is two results … `ok_real` … required `memory` job enforces it" | artifact `ok_real: true`, `ok_tier: true`; `.github/workflows/busty.yml` | measured | the `check_claims` command above |
| FS-19 | "The RSS test allocates a 64 MB statement table and asserts the process RSS falls" | `experiments/flat-store/tests/truncate.rs`, part of the 84 passing tests | measured | `cargo test --offline --test truncate` |
| FS-20 | "the **~150 MB budget**" | `ceiling_mb` 150.0 in `real-source.json`; the *bar* it stands in for is 831.9–851.0 MB (PG-2) | measured as a value, **and no longer read as the bar**: the README now carries the target-versus-bar section (831.9–851.0 MB) | same artifact, `ceiling_mb` |

The three sentences that contradicted the block at `79a57bc` ("over by -35.95", "missed at the tier
density", "`memory-tier` stays red") were gone at `8ef61c4`, but **one came back at `dbbf70f`**: the
paragraph above the markers says `ok_tier` is "enforced by the separate `memory-tier` job … and it is
red while that shape is over", while no `memory-tier` job exists in the workflow, the gate table
directly below says "the tier step in the `memory` job … ok", and the artifact reads `ok_tier: true`.
That paragraph is prose, not rendered, so `check_claims.py` cannot catch it — D-10, fixed in this change.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| FS-21 | "`ok_tier` … enforced by a step inside that same job" (was "the separate `memory-tier` job … red while that shape is over"; D-10 fixed in this change) | `.github/workflows/busty.yml` has jobs `selftest, memory, codegen, coverage, benchmark` — no `memory-tier` — and its tier step regrades the artifact in `memory`; the artifact's `ok_tier` is `true` | measured | `grep -n "memory-tier" .github/workflows/busty.yml`; `gh api repos/kridaydave/bustycom/actions/runs/47497980635/jobs --jq '.jobs[].name'` |

## 4. experiments/flat-bundle/README.md

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| FB-1 | dump is "`[header 32 B][index 40 B/item]`" | `bundle/src/format.rs` `HEADER_BYTES = 32`, `ENTRY_BYTES = 40` | measured | `grep -n HEADER_BYTES experiments/flat-bundle/bundle/src/format.rs` (and `ENTRY_BYTES`) |
| FB-2 | "the 10 ms whole-tree VmRSS sampler in `harness/core/sampler.py`" | `DEFAULT_INTERVAL_S = 0.010` | measured | `grep -n DEFAULT_INTERVAL_S harness/core/sampler.py` |
| FB-3 | "`P/X = W (1 + K) / n` (plus the process floor)" | algebra; consistent with the m5 grid's shape | derived | `cat ~/.capy/drive/captain-busting-bro/reports/m5-flat-bundle.md` §4–§5 |
| FB-4 | "39 MB per module over the **7.4 MB** MIR share is `1 + K = 39 / 7.4 ≈ 5.3`, so `K ≈ 4.3`" | M2's 39 MB and 7.4 MB, both external to the repo | extrapolated (external inputs) — the arithmetic is now right (D-4 fixed at `dbbf70f`); **the measured `K` now exists and is 4.96 (PG-9)**, so this row is the derivation the README prints, not the number to quote | `grep -n "7.4 MB" ~/.capy/drive/captain-busting-bro/reports/m5-flat-bundle.md` |
| FB-5 | "this stand-in measures `K ≈ 0`: its `build` arm's peak equals its `frontend` arm's peak to within 0.3% at 64 and 256 items" | `results/sweep-raw.json` (committed, #18), 49 rows; re-ran the README's own one-liner → `[1.0, 0.998, 0.998, 1.0, 1.0, 1.0]` | **measured** (in-repo, was unverified) | `cd experiments/flat-bundle && python3 -c "import json;d=json.load(open('results/sweep-raw.json'));f={(r['items'],r['arm'],r['workers']):r['maxrss_kb'] for r in d['rows']};print([round(f[(i,'build',w)]/f[(i,'frontend',0)],3) for i in (64,256) for w in (1,2,4)])"` |
| FB-6 | the grid "4 item counts x 3 worker counts x 2 arms, median of 3" and the crossover "1,2,4,8,16 × 1,2,4" | `results/sweep-raw.json` and `results/cross-raw.json` (committed) | **measured**, and its `noise` block says `level: busy`, `claimable: false`, load 7.02 on 4 threads — so RSS is claimed and wall is not | `python3 -c "import json;d=json.load(open('results/sweep-raw.json'));print(d['noise'],len(d['rows']))"` |
| FB-7 | "`n* ≈ 10 < 16`" / "`n* ≈ 21 > 16`" | arithmetic from M2's 17–21 MB and 39 MB per worker | extrapolated (external inputs) | same |
| FB-8 | "each carries its own `noise` block …, the fork floor measured in the same session (12,704 kB)" | `results/sweep-raw.json` `noise` (`busy`, `claimable: false`, `load1` 7.02, `normalized` 1.76) and `floor` | measured | same as FB-6 |

## 5. experiments/equiv/README.md (new at `dbbf70f`, #18)

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| EQ-1 | "It is runnable today … both halves are rustc 1.96.1, and the proof that the harness is not a rubber stamp is the null test (identical, character for character)" | ran here: `./scripts/equiv.py --reference "$(rustc --print sysroot)/bin/rustc" --suite object,diag` → `gate.ok: true`, 12 cases identical, 1.95 s. This host's rustc is **1.99.0**, not 1.96.1 | measured (runnable, null test); the 1.96.1 pairing is version-specific and not re-run | the command above |
| EQ-2 | "Exit 0 when the harness's own checks pass and every case agrees, 3 when a comparison differs or a self-check fails, 2 on bad input — including an empty corpus" | `scripts/equiv.py`; a candidate whose object differs exits 3 with the differences named, and since 2026-12-13 a candidate that refuses a fixture exits 3 naming that case `unavailable` rather than counting it as a difference | measured | `./scripts/equiv.py --reference "$(rustc --print sysroot)/bin/rustc" --suite object --json; echo $?` |
| EQ-3 | suite table: `object` = `crates/*.rs` × `-Copt-level=0,3`; `diag` = `diagnostics/*.rs`, one per error class | `experiments/equiv/crates` 4 files, `diagnostics` 8 files; the JSON `corpus` block lists them | measured | `ls experiments/equiv/crates experiments/equiv/diagnostics` |
| EQ-4a | "turns every object case red, **3 of 8** diagnostics" | **Corrected 2026-12-13 (master `5d816fe`).** The reading recorded here — `object` "8/8 differing (8 unexplained)" — was never a codegen comparison: all four fixtures were refused by this build, so every row carried `"candidate": null` and the harness counted a refusal as a difference. Measured on master with `compiler/target/debug/bustc` (md5 `c78b6083c858dd32d228b2094bccbe37`): 8 cases, **8 unavailable, 0 comparable** — the four refusals are `sqrt`/`atan2`, `fold` over an iterator, a match arm with a guard (and range, alternation and negative literals behind it), an `Option<{type parameter}>` and a slice of `&dyn Shape`. With the fixtures rewritten to constructs both compilers accept and the suite failing closed on a refusal, the same binary reads **8 cases compared, 8 differing, 8 unexplained**: a real object comparison, unexplained only because `bustc` refuses `--emit=llvm-ir` and so cannot be diagnosed by IR. The **nightly pairing** (1.96.1 vs nightly) this row's command names is not reproducible on this host — no nightly toolchain and no recorded `equiv.json` — so "turns every object case red" for that pairing and `diag`'s **3 of 8** stay **unverified**; nothing in the repository derives a number from them | measured for `bustc` (8 differing of 8 compared); **unverified** for the evening's nightly pairing | `./scripts/equiv.py --reference "$HOME/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc" --candidate "bustc=$PWD/compiler/target/debug/bustc" --suite object --json` |
| EQ-4b | "and **5 of 12** UI files" | not reproduced: `--suite ui` fetches rustc's `tests/ui/typeck` at the reference tag and needs network access this audit did not use | **unverified** — needs a recorded `equiv.json` from a `--suite ui` run | `./scripts/equiv.py … --suite ui --ui-count 12 --json` |
| EQ-5 | "A difference passes only when `known-differences.json` names its cause" | `experiments/equiv/known-differences.json` `differences: {}`; a candidate's object differences read `unexplained: 8` and the gate goes `ok: false`, and since 2026-12-13 a case nobody could compare (either side produced no object) reads `unavailable: n` and fails the gate by name instead | measured | `cat experiments/equiv/known-differences.json` |

`EQ-4a` was corrected in place on 2026-12-13. Its recorded object figure was a
refusal compared against an object — this build refused all four fixtures, so
every row had no candidate object — and the suite counted that as a difference.
The suite now has a third verdict, `unavailable`, which names the side that
produced nothing and fails the gate by case; the four fixtures were rewritten to
constructs both compilers accept, each dropped construct named in the fixture's
own header. `EQ-4b` stays as it was: unverified. The nightly pairing that
`EQ-4a` used to describe cannot be re-run on this host, and nothing else in the
repository derives a number from these rows.

## 6. The experiments added on 2026-12-05, and the 1M baseline

`experiments/store-peak`, `frontend-1m`, `mir-split` and `codegen-1m` (rows SP/FR/MS/CG below), then the
two front-end windows: `experiments/ast-window` (#28) and `experiments/typeck-window` (#27), then the
composed shape, `experiments/target-shape` (#33), then the monomorphisation window,
`experiments/mono-window` (#35), each in its own table below — eight experiments from that day. All
eight ship the artifact a rendered block is derived from, and all eight ship the checker that
re-derives it; every checker was run here. A ninth, `experiments/generics-cost` (KRI-21), sits here
too: its sessions are 2026-12-04's, it was cited for weeks before it was committed, and it is the
only one whose check runs inside `./busty selftest`. A tenth, `experiments/codegen-feed` (#44), is the
first codegen measurement in the section that is not a 1M one: it has two rungs and says so. An
eleventh, `experiments/typeck-blanket` (#51), prices the case `docs/typeck-per-item.md` §2 named and
could not price — the crate whose trait has a blanket impl, so that every concrete impl of it is a
candidate pair. The 1M baseline (`experiments/1m-baseline`, #19) closes the
section: §7's PG-1 and PG-3 quote two of its numbers, and its own page carries more.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| SP-1 | "**store process peak** 201.8 MiB (path row) / 155.99 MiB (folded)" at 1M, "tree PSS 200.0 / 154.3 MiB" — was 220.8 / 168.6 and 219.0 / 166.8 before the HIR node was packed (§12) | `experiments/store-peak/peak.json` `summary.per_rung`: 201.774 (201.680–201.867) and 155.990 (155.875–156.105) MiB, 2 reps each | measured | `python3 -c "import json;d=json.load(open('experiments/store-peak/peak.json'));[print(r['shape'],r['process_peak_mib'],r['process_peak_mib_range']) for r in d['summary']['per_rung'] if r['lines']==1000000]"` |
| SP-2 | "**peak ÷ rustc's 1M peak** 41.2–42.2× (path row) / 53.3–54.6× (folded)" — was 37.7–38.5× and 49.3–50.5× (§12) | `peak.json` `peak_basis_ratio`, denominator 8,318.6–8,509.6 MiB | measured both sides (PG-6 carries the pairing table) | `python3 -c "import json;d=json.load(open('experiments/store-peak/peak.json'));[print(r['shape'],r['peak_basis_ratio']) for r in d['summary']['per_rung'] if r['lines']==1000000]"` |
| SP-3 | "**overhead** = peak − arenas: 114.4 MiB (path row) / 88.2 MiB (folded)" — was 114.5 / 88.4 (§12) | `peak.json` `summary.per_rung[].overhead_mib` 114.441 / 88.234 (201.774 − 87.332, 155.990 − 67.756) | measured (arithmetic on the artifact) | same rows, `overhead_mib` |
| SP-4 | "peak ÷ the 831.9–851.0 MiB bar: 4.12–4.22× under / 5.33–5.46× under" — was 3.77–3.85× / 4.94–5.05× (§12) | `peak.json` `summary.ratios.rows`; 831.9 ÷ 201.774 and 831.9 ÷ 155.990 | measured (arithmetic) | same |
| SP-5 | the held-out 1M residual "-0.06%" (path) / "-0.24%" (folded) on a fit through 250k/500k — was +0.16% / -0.20% (§12) | `peak.json` `summary.slope[shape].held_out.residual_pct` | measured (fit and residual printed beside it) | same |
| SP-6 | "the 1M fingerprint here is reserved 91,574,620 B and HIR 59,664,372 B (4,972,031 x 12) … exactly the arena reading in `real-source.json`" — was 111,462,744 / 79,552,496 x 16 before §12 | `peak.json` `fingerprint`; `harness/tests/fixtures/claims/real-source.json` tier point | measured | `python3 -c "import json;print(json.load(open('experiments/store-peak/peak.json'))['fingerprint'])"` |
| SP-7 | "every ratio on this page is rendered, not typed" | `scripts/check_ratios.py` — ran here: `ok`, 2 pages, 0 problems | measured | `python3 scripts/check_ratios.py` |
| FR-1 | "peaks at **8,393.9 MB** on a plain build … and at 8,492.5 MB with the pass table on" | `frontend-1m/map.json` `rungs.1000000.process_peak_mb` 8,393.9 (arm `rlib`) and `ledger_arm_peak_mb` 8,492.5 | measured | `python3 -c "import json;r=json.load(open('experiments/frontend-1m/map.json'))['rungs']['1000000'];print(r['process_peak_mb'],r['ledger_arm_peak_mb'])"` |
| FR-2 | "Resident before `codegen_crate` starts is **5,787.5 MB**; the pre-codegen *peak* is **6,093.5 MB** … **71.75%** of the ledger arm's peak" | `map.json` `pre_codegen_peak_mb` 6,093.5 and `pre_codegen_peak_pct_of_ledger_arm_peak` 71.75; the class rows sum to 5,787.7 | measured | same artifact, same two fields |
| FR-3 | the 11-row ledger table (`parse_crate` … `codegen_crate` start) | `map.json` `rungs.1000000.ledger.points` (`kb`/1024) | measured — 10 rows re-checked cell by cell, 0 mismatches | `python3 -c "import json;[print(p['pass'],p['edge'],round(p['kb']/1024,1)) for p in json.load(open('experiments/frontend-1m/map.json'))['rungs']['1000000']['ledger']['points']]"` |
| FR-4 | the 13-row class table and its shares of the pre-codegen peak | `map.json` class rows and `coverage` (`sum_of_live_rows_mb` 6,093.6, `remainder_mb` −0.1) | measured | same artifact, `coverage` |
| FR-5 | "the **2,606.4 MB** from codegen's start to the process peak" | 8,393.9 − 5,787.5 | measured (arithmetic) | arithmetic |
| FR-6 | "the 500k table is **20,334,402 B and 228,548 rows** … the 4 MB head capture … sees **44,947 rows and `codegen_rows_in_table: 0`**" | `capture-cut-500k.json` and the table it was measured from (CI run 47497980635, `stderr_full_rep1.txt`, `sha256 8089fd1c…`) | measured — **re-derived here**: 20,334,402 B and the hash match; whole = 228,548 rows with 4 codegen rows, first 4 MB = 44,947 rows, 0 codegen rows | download the run's artifact, then `python3 -c "import hashlib;b=open(F,'rb').read();print(len(b),hashlib.sha256(b).hexdigest(),b.count(b'\ntime: '))"` |
| FR-7 | the "CI cannot hold the 1M tier" claim behind #24 | two parts, both measured: (a) plain 1M peaks 8,354.4–8,688.7 MB at 4 threads and 8,509.5–8,614.6 at 2 (CG-3) against the 5,500 MB ceiling, whose `gate.json` declines the tier; (b) FR-6's truncation, re-derived | measured | CG-3's command and `cat memory/gate.json` |
| FR-8 | "`-Zself-profile` … writes a **1,710 MB** profile file and costs **+1,901.6 MB** of peak … **55 of the 57** pass names" | `map.json` `profiler_cost_mb` 1,901.6 and `self_profile` block | measured | same artifact, `profiler_cost_mb` |
| FR-9 | "20 ms `VmRSS` sampler"; windows move "by at most 37.3 MB at 500k and 125.3 MB at 1M — the peak moves by 59.3 MB and 1,901.6 MB" | `scripts/arms.py` `time.sleep(0.02)`; `map.json` `repeatability`: `max_abs_diff_mb` 37.3 / 125.3, `peak_diff_mb` −59.3 / −1,901.6 | measured | `python3 -c "import json;m=json.load(open('experiments/frontend-1m/map.json'));print({k:v['repeatability'] for k,v in m['rungs'].items()})"` |
| MS-1 | "the `MIR_borrow_checking` window: **2,018.7 MB** at 1,000,000 lines, **33.1%** of the 6,093.5 MB pre-codegen peak" | 4,839.8 − 2,821.1 = 2,018.7 (FR-3 rows); 2,018.7 / 6,093.5 = 33.1% | measured (arithmetic on FR's artifact) | the FR-3 command |
| MS-2 | the sweep, contrast, statement-sweep and tier-fixture tables | `mir-split/split.json` over `cells-*.json`; `split.py --check` — ran here: `{"check": "ok", "rungs": ["100k","250k","500k"]}` | measured | `python3 experiments/mir-split/scripts/split.py --rung 100k=experiments/mir-split/cells-100k.json --rung 250k=experiments/mir-split/cells-250k.json --rung 500k=experiments/mir-split/cells-500k.json --flags experiments/mir-split/flags.json --tier-cells experiments/mir-split/cells-tier-250k.json --out experiments/mir-split --check` |
| MS-3 | "the 500k rung's 52,000-body pair was dropped … the next-largest cell predicts a **5,108 MB** peak, over the **4,500 MB** cap" | `cells-500k.json` `dropped`: `loan-52000x6`, `noloan-52000x6`, `predicted_peak_mb` 5,107.6 | measured | `python3 -c "import json;print(json.load(open('experiments/mir-split/cells-500k.json'))['dropped'])"` |
| MS-4 | "the delta is 10.1 MB against a rep spread of 9.00 MB … clears its own floor 1.13 times" | `split.json` `tier_probe` | measured — a small effect measured at the edge, and the README says so | same artifact, `tier_probe` |
| CG-1 | the four-rung block (frontend at codegen start, increment, IR build, CGU share, peak) | `codegen-1m/evidence/{100k-500k,1m}.json`; `check_codegen_claims.py` — ran here: `ok`, 0 problems | measured | `python3 scripts/check_codegen_claims.py` |
| CG-2 | the block's "CGU-split share of the 1-worker increment" column (`1955.8 MB of 3685.5 MB (53.1%)` at 1M) and the prose "the 16-way split's duplication is **53.1%** of the one-worker increment it is measured on — 1,955.8 MB of **3,685.5 MB**, both on `cgu16-t1`" | `1m.json` `duplication`: `split_cost_mb` 1,955.8 and `share_of_cgu16_increment_pct` 53.1 against `cgu16_ir_increment_kb` 3,773,960 (3,685.5 MB) | measured — **the denominator is now printed beside the numerator and named as the one-worker arm's** (D-14); 1,955.8 ÷ 3,685.5 = 53.1% | `python3 -c "import json;print(json.load(open('experiments/codegen-1m/evidence/1m.json'))['tiers']['1m']['duplication'])"` |
| CG-3 | "the 1M peak without any instrument is **8,354.4–8,688.7 MB** … with `-Ztime-passes` it is 9,655.2 MB"; plain at 2 threads 8,509.5–8,614.6 | `evidence/plain-1m.json` `rows`, 4 reps: `ru_maxrss_kb` 8,554,948 / 8,897,236 at 4 threads, 8,713,716 / 8,821,308 at 2 | measured | `python3 -c "import json;print(json.load(open('experiments/codegen-1m/evidence/plain-1m.json'))['median_by_threads_mb'])"` |
| CG-4 | "the matched comparison … +1,133.7 MB" of instrument (13.3%) | `1m.json` control: 9,655.2 instrumented − 8,521.5 plain at 4 threads = 1,133.7 (13.30%) | measured | `python3 -c "import json;d=json.load(open('experiments/codegen-1m/evidence/1m.json'));print(d['tiers']['1m'].get('control'))"` |
| CG-5 | "the honest range for the phase's increment at 1M is **2.06 GB to 3.57 GB**" | 2,060.5 MB (plan boundary pair, no instrument) to 3,574.6 MB (this instrument) | measured (arithmetic on two artifacts) | the two rows above |
| CG-6 | "64 and 256 units were not measured" at 1M; "per worker … `unclaimable`" | `1m.json` `shape.cgu_spread_kb: null`, `per_worker_above_noise: false`, `per_worker_mb` −84.9 | measured (the refusal is the claim) | same artifact, `shape` |

### The AST window — `experiments/ast-window` (#28, `a34bda5`)

The one window `frontend-1m` left uncut: `parse_crate`'s end boundary to `macro_expand_crate`'s end
boundary. The 100k grid ran on this device (`poopmachine`, 4 threads, `noise.level: busy`, load 6.77
on 4 threads = 1.69×, `can_claim_differences: false`) and has a second whole grid in `rep/`; 250k and
500k ran on the free Colab 2-core host `e0094dceaa79` (busy, one run per cell, so no repeat there).

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| AW-1 | the 1M window is **1,424.2 MB** | `ast-window/split.json` `window_1m.window_mb` 1,424.18, re-derived here from `frontend-1m/arms-1000000.json` arm **`frontend_no_profile`**: `macro_expand_crate` `rss_end` 1,493,380 kB − `parse_crate` `rss_end` 35,020 kB = 1,458,360 kB ÷ 1024. The *profiled* arm in the same file reads 1,425.32 MB (36,632 → 1,496,156 kB) and carries a 10,394.1 MB `ru_maxrss` against the unprofiled arm's 8,492.5 — the anchor takes the unprofiled arm, and the row does not say so | measured | `python3 -c "import json;a=json.load(open('experiments/frontend-1m/arms-1000000.json'))['arms']['frontend_no_profile']['time_passes']['rows'];d={r['pass']:r['rss_end_kb'] for r in a};print(d['macro_expand_crate']-d['parse_crate'],(d['macro_expand_crate']-d['parse_crate'])/1024)"` |
| AW-2 | "**381.1 MB** is AST node structs (**26.8%**)" | `arms-1000000.json` `arms.frontend_no_profile.input_stats.ast_post.total_bytes` 399,605,816 B = 381.09 MB over `total_items` 7,617,705; 381.09 / 1,424.18 = 26.76% | measured | `python3 -c "import json;s=json.load(open('experiments/frontend-1m/arms-1000000.json'))['arms']['frontend_no_profile']['input_stats']['ast_post'];print(s['total_bytes'],s['total_items'],round(s['total_bytes']/2**20,2))"` |
| AW-3 | "**58.1 MB** of that is the span field" | 7,617,705 nodes × 8 B = 60,941,640 B = 58.12 MB (4.08%). The 8 B is `Span` = two `u32`s in 1.96.1 — a size read from the compiler, not a measurement here; the block labels the row "measured count x upstream size" | measured count × upstream size | the AW-2 command, then `7_617_705*8/2**20` |
| AW-4 | "**107.5-253.2 MB** is attribute token streams (**7.5-17.8%**)" | 264,448 attribute nodes (`ast_post.by_class.Attribute` 8,462,336 B ÷ 32 B) × 426.08 B (`base -> attrs-2`, 100k) = 107.46 MB, and × 1,003.8 B (`attrs-dense -> attrs-dense-2`, 250k) = 253.16 MB. The high end rests on a **one-run 250k cell on the Colab host**; the block's range is that spread, not a confidence interval | extrapolated (two slopes, one count) | `python3 -c "import json;s=json.load(open('experiments/frontend-1m/arms-1000000.json'))['arms']['frontend_no_profile']['input_stats']['ast_post']['by_class'];n=s['Attribute']//32;print(n,round(n*426.08/2**20,1),round(n*1003.8/2**20,1))"` |
| AW-5 | "**7.2 MB** is the interned name text (**0.5%**)" | `census-1000000.json` `symbols.distinct` 100,032 × 75.23 B (`names-locals`, 100k) = 7.18 MB, 0.50%. The same census supports a second, independent estimate: `distinct_bytes` 1,276,395 × 6.19 B/byte (`names-locals -> names-locals-long`) = **7.53 MB**, 5% above the row. The row takes the smaller of the two; either way the table's smallest line | extrapolated | `python3 -c "import json;c=json.load(open('experiments/ast-window/census-1000000.json'))['symbols'];print(c['distinct'],round(c['distinct']*75.23/2**20,2),round(c['distinct_bytes']*6.19/2**20,2))"` |
| AW-6 | "**25.8 MB** is source text resident (**1.8%**)" | census `source_bytes` 25,541,624 × 1.06 B/byte (`base -> pad-8`, 100k) = 25.82 MB. The lever adds **comment** bytes, so the slope is one long comment token per cell applied to every source byte — the row is labelled extrapolated for that reason | extrapolated | `python3 -c "import json;c=json.load(open('experiments/ast-window/census-1000000.json'));print(c['source_bytes'],round(c['source_bytes']*1.06/2**20,2))"` |
| AW-7 | "**756.9-902.6 MB** — **53.1-63.4%** — is the container and allocator backing" | the window less the node, source, name and attribute rows (1,424.18 − 381.09 − 25.82 − 7.18 − 107.46 = 902.63; − 253.16 = 756.93). It is a **difference of the rows above**, so it inherits their statuses: the range is the attribute row's spread, and nothing measures backing directly | difference (not an independent measurement) | `python3 -c "import json;w=json.load(open('experiments/ast-window/split.json'))['window_1m'];print(w['backing_low_mb'],w['backing_high_mb'],w['named_low_mb'],w['named_high_mb'])"` |
| AW-8 | "the held-out error of the residual model … is **1.3%** of the non-node residual" | `split.json` `nodes`: `residual_mb = 22.55 + 2.642 × nodes_mb`, least squares on the `base` cell at 100k / 250k / 500k (measured 107.79 / 244.67 / 458.38 against predicted 109.98 / 241.16 / 459.70); at 1M it predicts **1,029.39 MB** against **1,043.09 MB** measured, 1.33% on the prediction (1.31% on the measurement) | extrapolated (fit validated by one held-out point) | `python3 -c "import json;n=json.load(open('experiments/ast-window/split.json'))['nodes'];print(n['floor_mb'],n['k_bytes_per_node_byte'],[(r['rung'],r['predicted_mb'],r['measured_mb']) for r in n['rows']])"` |
| AW-9 | the 27-row levers table and every row of the block | `scripts/split.py --check` — ran here: `{"split": "experiments/ast-window/split.json", "problems": []}`. It re-derives `split.json` from the three arms plus the 100k repeat grid and diffs the README's claims block character for character, so no lever, share or sentence above can drift from the artifacts | measured | `python3 experiments/ast-window/scripts/split.py --arms 100000=experiments/ast-window/arms-100000.json --arms 250000=experiments/ast-window/arms-250000.json --arms 500000=experiments/ast-window/arms-500000.json --rep 100000=experiments/ast-window/rep/arms-100000.json --anchor experiments/frontend-1m/arms-1000000.json --census-1m experiments/ast-window/census-1000000.json --out experiments/ast-window --check` |
| AW-10 | "three malloc arms within 1 MB … the residual is live storage" | `arms-100000.json` cells `malloc-trim` 140.04, `malloc-mmap` 141.05, `malloc-top` 140.86 MB against `base` 140.89 (deltas −0.85 / +0.16 / −0.03). The `base` cell's own rep spread is **0.25 MB**, so two of the three are inside the noise of the same cell and the third is 3.4× it — the claim "no allocator setting returns the bytes" holds, the 1 MB is a bound not a resolution | measured | `python3 -c "import json;c=json.load(open('experiments/ast-window/split.json'))['rungs']['100000']['cells'];b=c['base']['window_mb'];[print(k,c[k]['window_mb'],round(c[k]['window_mb']-b,2)) for k in ('malloc-trim','malloc-mmap','malloc-top')]"` |
| AW-11 | "resident at the end of expansion **175.1 / 361.9 / 658.4 MB**, the process then peaks at **921.6 / 2,059.9 / 3,806.2 MB**" | each rung's `base` cell `expand_end_mb` and `peak_mb` in `arms-100000/250000/500000.json`; the differences the block prints (746.5 / 1,698.0 / 3,147.8 MB built after the AST exists) are those two numbers subtracted | measured | `python3 -c "import json;d=json.load(open('experiments/ast-window/split.json'))['rungs'];[print(r,d[r]['cells']['base']['expand_end_mb'],d[r]['cells']['base']['peak_mb']) for r in sorted(d)]"` |
| AW-12 | "the 1M rows … are extrapolations from the rungs it did measure, with their held-out error printed beside them" | checked row by row: of the six 1M rows, **two are measured** (total, node structs), one is a measured count × a compiler constant (spans), one is a difference (backing), and three are extrapolations (source, names, attributes). No 1M number is called measured that is not one of the first two | measured (the labelling) | the AW-1 … AW-7 rows |

### The typeck window — `experiments/typeck-window` (#27, `d37e0be`)

`type_check_crate`'s start boundary to its end boundary, split into the `coherence_checking` pass that
shares that boundary pair and the checker's own `proper` part. Every arm ran with glibc trim disabled
(`MALLOC_TRIM_THRESHOLD_=-1`), on this device, 2 reps per cell, `noise.level: busy` (load 8.52 on 4
threads = 2.13×), `can_claim_differences: false`.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| TW-1 | the 100k window is **118.11 MB** | `split.json` `composition_total_mb` 118.11 — the **no-trim** `base-nt` cell, 2 reps. The ladder's 100k row reads **117.97 MB** because it is the default-allocator `base` cell; both are named in their tables, and the 0.14 MB between them is the allocator basis | measured | `python3 -c "import json;d=json.load(open('experiments/typeck-window/split.json'));print(d['composition_total_mb'],[(r['lines'],r['window_mb']) for r in d['ladder'][:3]])"` |
| TW-2 | "impl coherence … **49.65 MB**, 42.0%" | `split.json` `composition[0]`, basis "measured (its own pass row)": `coherence_checking`'s `rss_start..rss_end` over every rep of every arm | measured | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['composition'][0])"` |
| TW-3 | "the type checker on items and signatures **12.21 MB**, 10.3%" | `composition[1]`, basis "measured (stub arm)": the same crate with every `probe_*` body replaced by `unimplemented!()` (`stub-nt` 18.99 MB) | measured | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['composition'][1])"` |
| TW-4 | "the type checker on bodies **56.2 MB**, 47.6%" | `composition[2]` = TW-1 − TW-2 − TW-3 (118.11 − 49.65 − 12.21 = 56.25); a difference of measured rows, and the block says so | measured (difference) | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['composition'][2])"` |
| TW-5 | "of which distinct generic instantiations **29.08 MB**, 24.6%" | 9,576 instantiations × 3.11 kB; `types` − `ctrl` = 155.08 MB over 51,072 arm instantiations, corrected for the 102,144 calls the arm also adds at 0.222 kB (22.16 MB) → 3.109 kB each | measured | `python3 -c "import json;d=json.load(open('experiments/typeck-window/split.json'));print(d['per_unit']['per_instantiation'])"` |
| TW-6 | "of which region and borrowing state **15.41 MB**, 13.0%" | `base` − `loans=False`, same items and bodies (`loans-nt`) | measured | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['composition'][4])"` |
| TW-7 | "of which generic calls (inference, substitution) **6.92 MB**, 5.9%" | 31,922 calls × 0.222 kB; `infer` − `ctrl` = 11.08 MB over 51,072 calls in the arm | measured | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['per_unit']['per_generic_call'])"` |
| TW-8 | "per-node `TypeckResults` tables **0.0 MB** … not resolvable on `proper` (band 6.2 MB)", with "`ctrl` minus `pad` is **−3.6 MB** … over **344,736** added nodes" and "the layout arithmetic for `TypeckResults` is **73 B/node**" | `per_unit.per_node`: `mb` −3.62, `units` 344,736, `band_mb` 6.18 (the `ctrl`-nt cell's own rep spread, 6.20, which is wider than the delta, so the band includes zero). The 73 B/node is **layout arithmetic** from `m3-typeck-residency.md`, worth 20.3 MB at this rung's 291,906 nodes and 203.2 MB at the 1M node count; **this crate does not reproduce it** and the row is published as a band, not a cost. The two things a reader must not do: quote 73 B/node as measured, or quote 0.0 MB as "the tables are free" | measured (the negative result is the claim) | `python3 -c "import json;d=json.load(open('experiments/typeck-window/split.json'));print(d['per_unit']['per_node'])"` |
| TW-9 | "unattributed **4.78 MB**, 4.1%" | `composition[7]`, the residual after the three knobs; 4.78 MB over 3,192 bodies = 1.5 kB per body, the same size as the per-node band | measured (residual) | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['composition'][7])"` |
| TW-10 | "**38.7 MB** of 659.4 MB measured (5.9%), at most **152.1 MB** by the layout arithmetic (23.1%)" | `attribution_1m`: `droppable_measured_mb` 38.7 = 6.92 / 118.11 × 659.4 — the inference share **measured at 100k** carried to the map's 1M window; `droppable_arithmetic_mb` 152.1 = (6.92 + 20.3) / 118.11 × 659.4, where 20.3 is the 73 B/node figure. So the second figure is arithmetic (labelled), and the first is an extrapolation to 1M. Since `e1974ed` the block calls it **carried from the 100,000-line rung** and names the rung, and it prints the node-scaled reading and its 241.9 MB ceiling beside it (D-16, closed). **Quote the bound, and quote it as arithmetic** | extrapolated to 1M | `python3 -c "import json;a=json.load(open('experiments/typeck-window/split.json'))['attribution_1m'];print(a['droppable_measured_mb'],a['droppable_arithmetic_mb'],a['typeckresults_note'])"` |
| TW-11 | the ladder and both fits: "**418.8 MB per Mline**, intercept **75.2 MB**", predicted 494.0 against 659.4 held out (+165.4, **33.48%**, "1.32x" the 125.3 MB published repeatability); own fit 978.6 / 20.11 → 264.76 predicted against 283.23 (+18.47, **6.98%**) | `split.json` `ladder` (50k 69.04, 100k 117.97, 250k 283.23 device, 2 reps each; 500k 284.6 and 1M 659.4 from `map.json`, trim on, one rep per arm) and `slope.map_fit` / `slope.own_fit`. The verdict is "not settled at this head", and the block's own numbers support it | measured arithmetic / extrapolated fit | `python3 -c "import json;d=json.load(open('experiments/typeck-window/split.json'))['slope'];print(d['map_fit'],d['own_fit'])"` |
| TW-12 | the 1M attribution: coherence **276.9**, items **67.9**, bodies **313.9** of which instantiations 162.2, regions 85.7, calls 38.9, tables 0.0, unattributed 27.0 MB | shares measured at 100,000 lines × the map's 659.4 MB; the artifact's own basis says "a composition, not an independent 1M measurement", and each row carries that label | extrapolated | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['attribution_1m']['parts'])"` |
| TW-13 | the window's guards | `harness/tests/test_typeck_window.py` — **10 tests, OK** here: the split re-derives from the committed cells, the README block re-renders character for character, one edited number fails the check, no published number sits outside the block, `base` is the repository's fixture byte for byte, every knob lands exactly once per body | measured | `python3 -m unittest harness.tests.test_typeck_window` |

### The composed shape — `experiments/target-shape` (#33, `d891e0b`)

The four earlier experiments' removals, put together and measured: one front end that streams a tier
file by file into the flat store and a per-item bundle, then a separate read pass over the bundle. It is
a **prototype**, and the page says so at the top and again in "What this is not": no type checking, no
MIR, no codegen, no metadata, a stand-in backend, and no CI job runs it. Stages are measured as separate
processes on two hosts — 10k and 250k on this device, 1M on the free Colab CPU runtime.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| TS-1 | the rung table: composed peak **4.4 / 27.3 / 93.3 MiB**, batch peak **5.2 / 47.3 / 177.2**, "holding the crate costs" **0.8 / 19.9 / 83.9**, "store arenas (MB)" **0.8 / 21.0 / 84.1** | `results/peak.json` `summary.per_rung`: `max_over_stages_mib` 4.393 / 27.346 / 93.291, `batch_peak_mib` 5.194 / 47.267 / 177.228, `holding_cost_mib` 0.801 / 19.921 / 83.937, `store_reserved_mb` 0.816 / 21.018 / 84.092. Two bases on one row on purpose — arenas are decimal MB, peaks are MiB — and each column says which | measured | `python3 -c "import json;d=json.load(open('experiments/target-shape/results/peak.json'))['summary']['per_rung'];[print(r['tier'],r['max_over_stages_mib'],r['batch_peak_mib'],r['holding_cost_mib'],r['store_reserved_mb']) for r in d]"` |
| TS-2 | the shape table: **86 / 2,144 / 8,570** files, **1,782 / 45,258 / 181,069** items, **31,967 / 815,063 / 3,261,385** HIR rows, **1,026 / 26,124 / 104,526** bodies, bundle **0.87 / 22.31 / 89.34 MB**, index **0.07 / 1.81 / 7.24 MB**, largest block **1,549 B** | same artifact, `files` / `items` / `hir_rows` / `bodies` / `bundle_bytes` (874,683 / 22,312,991 / 89,336,619) / `index_bytes` (71,280 / 1,810,320 / 7,242,760) / `max_block_bytes` | measured | `python3 -c "import json;d=json.load(open('experiments/target-shape/results/peak.json'))['summary']['per_rung'];[print(r['tier'],r['files'],r['items'],r['hir_rows'],r['bodies'],r['bundle_bytes'],r['index_bytes'],r['max_block_bytes']) for r in d]"` |
| TS-3 | the 1M stage table: front stream **93.3** on both bases, batch **177.2**, read one-at-a-time **2.4 process / 16.1 `ru_maxrss`**, read holding the index **16.0 / 16.1**, "the floor measured on these forks was **16.2 MiB**" | `per_rung[2]`: `stages_mib` front-stream 93.291, front-batch 177.228, read-pread **2.371**, read-hold 16.0; `stages_maxrss_mib` read-pread **16.056**, read-hold 16.055; `fork_floor_mib` **16.176**. The two read rows are exactly where the bases disagree, and the page prints both rather than choosing | measured | `python3 -c "import json;r=json.load(open('experiments/target-shape/results/peak.json'))['summary']['per_rung'][2];print(r['stages_mib'],r['stages_maxrss_mib'],r['fork_floor_mib'])"` |
| TS-4 | "the store is the published ingest's … `sha256` of `codec::encode(store)` … **identical**" | `rows[]` stage `check-store-digest`, `stream` == `audited` at every tier: 1M `8a7b9b98095985c3…`, 250k `eac07397089f9f67…`, 10k `4dbf76822b882dd9…` | measured | `python3 -c "import json;[print(r['tier'],r['stream']==r['audited']) for r in json.load(open('experiments/target-shape/results/peak.json'))['rows'] if r['stage']=='check-store-digest']"` |
| TS-5 | "the stream lost nothing … `sha256` of `stream.bundle` against `batch.bundle` … **identical**" | `rows[]` stage `check-bundles-identical` `bundle_sha256` per tier: 1M `a188d733c5e59377…`, 250k `2e964cd107156aa3…`, 10k `eedc15cc41e0bcc7…` — one digest per tier, so both modes wrote the same bytes | measured | `python3 -c "import json;[print(r['tier'],r['bundle_sha256'][:16]) for r in json.load(open('experiments/target-shape/results/peak.json'))['rows'] if r['stage']=='check-bundles-identical']"` |
| TS-6 | "the bundle is the store's rows … re-ingests and compares every row … **0 mismatches**" | `rows[]` stage `check-rows` `report`: at 1M `items_checked` 181,069, `hir_checked` 3,261,385, `bodies_checked` 104,526, `stmts_checked` 209,047, `locals_checked` 168,492, `scopes_checked` 104,528, `spans_checked` 3,261,385, `mismatches` **0**, `ok: true`; the same at 250k and 10k, both reps | measured | `python3 -c "import json;[print(r['tier'],r['report']['items_checked'],r['report']['mismatches'],r['ok']) for r in json.load(open('experiments/target-shape/results/peak.json'))['rows'] if r['stage']=='check-rows']"` |
| TS-7 | "under rustc's pre-codegen set **65.32×** … 6,093.5 MiB ÷ 93.291 MiB" | `comparison.under_rustc_pre_codegen_x` **65.32** = 6,093.5 ÷ 93.291, MiB both sides (`frontend-1m/map.json`'s `pre_codegen_peak_mb` is `kB / 1024`, and the row says so) | measured, one basis — until `7a0fec4` it read **62.29×**, which divided that MiB numerator by a decimal-MB denominator: 4.63% low, a 1.0486× shift (D-18, fixed) | `python3 -c "import json;c=json.load(open('experiments/target-shape/results/peak.json'))['summary']['comparison'];print(c['under_rustc_pre_codegen_x'],round(6093.5/93.291,2))"` |
| TS-8 | "the 150 MB internal target: **65.2%** of it" | `of_the_target_pct` 65.22 = 97.82 MB ÷ 150.0 MB — decimal on both sides, consistent | measured | `python3 -c "import json;c=json.load(open('experiments/target-shape/results/peak.json'))['summary']['comparison'];print(c['of_the_target_pct'],c['target_mb'])"` |
| TS-9 | "the 832–851 MiB bar (a tenth of rustc's 1M peak): **8.92–9.12×** under … 831.9 MiB ÷ 93.291 MiB and 851.0 MiB ÷ 93.291 MiB" | `under_the_bar_x` [8.92, 9.12] = 831.9 ÷ 93.291 and 851.0 ÷ 93.291, MiB on both sides, both operands printed | measured | `python3 -c "import json;c=json.load(open('experiments/target-shape/results/peak.json'))['summary']['comparison'];print(c['under_the_bar_x'])"` |
| TS-10 | "the store's own process, published path, same run **167.6 MiB** … the audit this front half drops **74.3 MiB** … `store-peak` … **168.6 MiB**" | `per_rung[2].stages_mib['store-audited']` **167.627**, `audit_cost_mib` **74.336** (167.627 − 93.291), and `experiments/store-peak/peak.json` 168.565 for the other session — the page's reading (the audit is the crate's own shape held resident a second time) is an interpretation, and it is labelled as one | measured (arithmetic on two artifacts) | `python3 -c "import json;r=json.load(open('experiments/target-shape/results/peak.json'))['summary']['per_rung'][2];print(r['stages_mib']['store-audited'],r['audit_cost_mib'])"` |
| TS-11 | "the composed-peak curve is **89.3 MiB per MLOC with a 4.2 MiB intercept**, and … predicts the top one to **6.20%**" | `peak_per_mloc_mib` 89.349, `intercept_mib` 4.15, `held_out_residual_pct` 6.199: fitted on the two **device** rungs and held out at the **Colab** 1M rung, so it is a fit across hosts and the page calls it "the cross-host extrapolation it is" | extrapolated | `python3 -c "import json;s=json.load(open('experiments/target-shape/results/peak.json'))['summary'];print(s['peak_per_mloc_mib'],s['intercept_mib'],s['held_out_residual_pct'])"` |
| TS-12 | "every `Item` row in the store carries the previous definition's id: at 1M that is **181,068 rows of 181,069**" | `store_misgrouped_nodes` 181,068 against `items` 181,069 (1,781 of 1,782 at 10k, 45,257 of 45,258 at 250k), with `mismatches: 0` because `verify` groups the store the way the counter announces it. A defect in the **store's counting**, stated rather than worked around; the store's bytes are unaffected | measured | `python3 -c "import json;d=json.load(open('experiments/target-shape/results/peak.json'))['summary']['per_rung'];[print(r['tier'],r['store_misgrouped_nodes'],r['items']) for r in d]"` |
| TS-13 | the rendered block, and every number on the page | `scripts/check_render.py --mutate --text` — ran here: `{"ok": true, "problems": [], "mutations": {"caught": 106, "missed": 0}}`. It re-renders the block from `peak.json` character for character, **fails if any number outside the block is not inside it**, fails a printed multiple whose operands are not in one unit or whose value is not their quotient, and flips every numeric token in the block in turn (106 since `7a0fec4`) | measured | `python3 experiments/target-shape/scripts/check_render.py --mutate --text` |
| TS-14 | the scope labels: "**Not a compiler** … the comparison against rustc measures the distance between a store and a compiler, not a speed-up", "Not a wall-time result", "Not CI-gated" | README "What this is not", and the block's own line "rustc was measured at 1,000,000 lines and nowhere else, so every cell that divides by it is a reference point for that rung" | measured (the labelling) — this is the one experiment in §7 whose page is not a compiler result *and* says so in three places | — |
| TS-15 | the fixtures: 1M **8,570 files / 25,541,619 B / `sha256 555e9ade…`**, 250k 2,144 / 6,325,399 B, 10k 86 / 246,192 B | `fixtures` block, with `generator_sha256` per tier. 25,541,619 is the ingest's own byte count for the tree PG-3 records at 25,541,624 generator bytes (the generated header line), the same 5-byte difference the flat store's README documents | measured | `python3 -c "import json;f=json.load(open('experiments/target-shape/results/peak.json'))['fixtures'];[print(k,v['files'],v['bytes'],v['sha256'][:16]) for k,v in f.items()]"` |

### The monomorphisation window — `experiments/mono-window` (#35, `5c92e50`)

The front-end map's `monomorphization_collector_graph_walk` window — that pass's end boundary minus
`misc_checking_3`'s — split by construction: the same crate rendered three times (`generic` as
published, `tiny` with every instance's body cut to one statement, `nongen` with no instance at all),
plus a sweep of cells that move one thing. Tier rungs ran on the free Colab CPU runtime
(`085ca4e9b572`, 2 cores, 12,975 MB) — the host shape the map was measured on — and the sweeps on the
device. `noise.level: busy`, `can_claim_differences: false` at every tier rung; RSS and bytes only, no
wall time quoted anywhere.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| MW-1 | the window is **994.43 MB** at 1,000,000 lines: **16.3%** of the 6,093.5 MB pre-codegen peak and **17.2%** of the 5,787.5 MB resident when `codegen_crate` starts | `split.json` `tiers.1000000.map_window_mb` 994.43, `map_share_of_peak_pct` 16.3, `map_share_of_resident_pct` 17.2; the operands are `experiments/frontend-1m/map.json`'s `pre_codegen_peak_mb` 6,093.5 and `ledger.points` (codegen start 5,787.5) | measured | `python3 -c "import json;t=json.load(open('experiments/mono-window/split.json'))['tiers']['1000000'];print(t['map_window_mb'],t['map_share_of_peak_pct'],t['map_share_of_resident_pct'])"` |
| MW-2 | the rung table: window **260.05 / 504.93 / 994.43**, tiny **203.39 / 384.52 / 755.88**, nongen **117.72 / 230.78 / 451.09**; instances 87,902 / 175,902 / 351,818 and 63,926 / 127,926 / 255,866; "probe vs map" **−0.108% / −0.127% / carried** | `split.json` `tiers` per rung: `arms`, `instances`, `map_window_mb` (260.33 / 505.57 / 994.43), `map_vs_probe_pct`. At 1M the `generic` arm is **carried** (`generic_window_source: "carried: experiments/frontend-1m/map.json"`), so the 1M `probe vs map` cell reads "carried" rather than a number | measured (1M generic carried from the map) | `python3 -c "import json;d=json.load(open('experiments/mono-window/split.json'))['tiers'];[print(r,d[r]['arms'],d[r]['instances'],d[r]['map_vs_probe_pct'],d[r]['generic_window_source']) for r in sorted(d)]"` |
| MW-3 | the composition at 1M: floor **451.09 MB (45.40%)**, instance set **304.79 (30.60%)**, clones **238.55 (24.00%)**; "the three shares hold across rungs — 45.7/30.4/23.8 at 500k; 45.3/32.9/21.8 at 250k" | `tiers.1000000` `floor_mb` / `set_mb` / `clones_mb` and `floor_share_pct` 45.4, `set_share_pct` 30.6, `clones_share_pct` 24.0; the other rungs' shares are the same fields at 250000 and 500000 | measured | `python3 -c "import json;d=json.load(open('experiments/mono-window/split.json'))['tiers'];[print(r,d[r]['floor_mb'],d[r]['set_mb'],d[r]['clones_mb'],d[r]['floor_share_pct'],d[r]['set_share_pct'],d[r]['clones_share_pct']) for r in sorted(d)]"` |
| MW-4 | "per instance: the set is **1,249 B over 255,866** instances and the clones are **711 B over 351,818** — different denominators" | `set_bytes_per_instance` 1,249.0 and `clones_bytes_per_instance` 711.0, against `instances.tiny` 255,866 and `instances.generic` 351,818. The page prints both denominators because `tiny` instantiates fewer helpers per item than the crate does | measured | `python3 -c "import json;t=json.load(open('experiments/mono-window/split.json'))['tiers']['1000000'];print(t['set_bytes_per_instance'],t['instances']['tiny'],t['clones_bytes_per_instance'],t['instances']['generic'])"` |
| MW-5 | "a per-item feed … removes **543.34 MB of 994.43 MB, 54.6%** of the window", and does not remove the floor at 451.09 MB (45.4%); since the per-item note the page says how that floor is *paid* — one item's body at a time rather than every item's at once — and MW-12 to MW-15 carry that reading | arithmetic on MW-3's rows (304.79 + 238.55 = 543.34; 543.34 / 994.43 = 54.64%), rendered from `set_mb` + `clones_mb` by `split.py`; the floor share is `floor_share_pct` | measured (arithmetic on the split's own rows) | `python3 -c "import json;t=json.load(open('experiments/mono-window/split.json'))['tiers']['1000000'];f=t['set_mb']+t['clones_mb'];print(round(f,2),round(100*f/t['window_mb_used'],2))"` |
| MW-6 | "the store's type arena, for comparison (`type_arena_bytes`) **3.25 MB**, 0.33%" | `split.json` `store.type_arena_bytes` 3,408,180 B = 3.25 MiB, from `experiments/frontend-1m/store-1m.json` `point.type_arena_bytes`; the row says "not in this window at all" — it is the store's own accounting, not a rustc measurement | measured | `python3 -c "import json;print(json.load(open('experiments/frontend-1m/store-1m.json'))['point']['type_arena_bytes'], json.load(open('experiments/mono-window/split.json'))['store']['type_arena_bytes'])"` |
| MW-7 | the sweep's seven per-unit rows (an instance 1.9627 / 1.0043 kB, a plain root 4.5475 kB, a statement 0.5264 kB, a distinct type argument 0.9405 kB at depth 3 and 6.6862 kB at depth 5, and a level of nesting **−208.2133 kB, inside spread**) | `split.json` `units[]`: each row's `kb_per_unit`, `delta_kb`, `units`, `spread_kb`, `clears`, and its two cell names. The nesting row's delta is −624.6 kB against a 2,480 kB spread, so it is marked `inside spread` and is not quoted as a cost anywhere on the page | measured (one row inside its spread, and labelled) | `python3 -c "import json;[print(u['what'],u['kb_per_unit'],u['delta_kb'],u['spread_kb'],u['clears']) for u in json.load(open('experiments/mono-window/split.json'))['units']]"` |
| MW-8 | the rung table's host and claimability: `085ca4e9b572`, `busy`, `can_claim_differences: false`, widest rep spread **1,972 / 2,100 / 2,540 kB** | `split.json` `tiers.*.host`, `noise`, `claimable`, `rep_spread_kb` (250k generic 1,972; 500k generic 2,100; 1M tiny 2,540 — the 1M generic arm has no spread because it is carried, and the artifact says `null` rather than inventing one) | measured | `python3 -c "import json;d=json.load(open('experiments/mono-window/split.json'))['tiers'];[print(r,d[r].get('host_name') or d[r].get('host'),d[r]['noise'],d[r]['claimable'],d[r]['rep_spread_kb']) for r in sorted(d)]"` |
| MW-9 | the page and `split.json` re-derive | `scripts/split.py --check` — ran here: `{"check": "ok", "tiers": ["1000000", "250000", "500000"], "cells": 21}`, which re-renders the page from the committed cells; `harness/tests/test_mono_window.py` **14 tests OK** (13 before #73 added the D-30 lifetime test), including that the three arms are the same crate (same lines, leaves, items) and that the 250k/1M renders are the trees `frontend-1m` measured | measured | `python3 experiments/mono-window/scripts/split.py --out experiments/mono-window --check && python3 -m unittest harness.tests.test_mono_window` |
| MW-10 | the scope: "No wall time is quoted anywhere"; "Not here: codegen … the store's own process peak … what a per-item feed would cost to build, and any feasibility claim beyond the measured split" | README §"Where each rung was measured" and §"Not here"; the split carries `wall_ms` per cell but no row of the page quotes one | measured (the labelling) | — |
| MW-11 | "the plan … priced that index at **~194 MB** and a later measurement at **15–29 MB** (`docs/claim-ledger.md`, FS-17)" | this ledger's §3 FS-17, which is **unverified in the repo** — the numbers come from BUST-11, outside it ("distinct monomorphised types run ~22 per 1,000 lines"; 176,855 lines, six crates). The citation is correct; the status travels with it | **unverified** (external to the repository) | the FS-17 row |
| MW-12 | the no-instance window is **created inside** the window and kept: the same crate's process reads **3,474.75 MB** at `misc_checking_3`'s end, **3,925.84 MB** at the graph walk's end and **3,946.43 MB** at the end of `partition_and_assert_distinct_symbols` | `cells-tier-1000000.json` `arms.nongen.reps[*].ledger` `open_kb` / `close_kb` / `partition_end_kb`, meaned over the arm's two reps and divided by 1024; `docs/mono-per-item.md` renders these from the artifact | measured (the two arms are the same crate; both reps exit 0) | `python3 -c "import json;a=json.load(open('experiments/mono-window/cells-tier-1000000.json'))['arms']['nongen']['reps'];[print(r['ledger']['open_kb']/1024,r['ledger']['close_kb']/1024,r['ledger']['partition_end_kb']/1024) for r in a]"` |
| MW-13 | **11.39 kB per mono item** at 1M: the 451.09 MB no-instance window over the arm's own census of **40,563** mono items | `experiments/mono-window/cells-tier-1000000.json` `arms.nongen.reps[*].ledger.window_kb` (461,460 and 462,372 kB) and the census from `arms.nongen.count.mono_items_total` 40,563; the rate is a per-item *net live growth*, not a per-item allocation | measured (rate is arithmetic on two measured fields) | `python3 -c "import json;a=json.load(open('experiments/mono-window/cells-tier-1000000.json'))['arms']['nongen'];w=sum(r['ledger']['window_kb'] for r in a['reps'])/2;print(round(w/a['count']['mono_items_total'],3))"` |
| MW-14 | the floor's two axes at 12,000 roots: windows **54.12 / 60.68 / 47.34 / 40.19 MB** at 1/2/8/32 statements and **53.99 / 64.54 MB** with `-Zmir-opt-level=0` at 2 and 32; per mono item **2.31 / 2.59 / 2.02 / 1.71 kB**; process peaks **484.7 / 511.0 / 789.9 / 2,011.0 MiB**; the optimizer's passes are **6.69 MB of 60.68 MB (11.0%)** at 2 statements and **negative** at 32 (−24,942 kB, clearing an 8,072 kB spread) | `cells-body.json` `derived.arms[*]` (`window_kb`, `per_item_kb`, `peak_mib`) and `derived.mir0`; the direction is `derived.statement_pairs` — s2→s32 is −20,984 kB against an 8,072 kB spread (`clears: true`) | measured, device, `noise.level` busy, `can_claim_differences` false: RSS only, no wall | `python3 -c "import json;d=json.load(open('experiments/mono-window/cells-body.json'))['derived'];[print(k,round(v['window_kb']/1024,2),round(v['per_item_kb'],2),round(v['peak_mib'],1)) for k,v in d['arms'].items()]"` |
| MW-15 | the crate-wide record set: **10.1 MB (judgement, ±2x: 5.0-20.2 MB), 2.2%** of the 451.09 MB, and the per-item pipeline's replacement index is **40.0 B per item / 7,242,760 B at 1M** | the record rows are layout arithmetic — `rustc_monomorphize/src/collector.rs` at 1.96.1 for the structures (`UsageMap`'s two `UnordMap<MonoItem, Vec<MonoItem>>`, `SharedState`'s two `UnordSet<MonoItem>`, `CodegenUnit.items`) and MW-11's census for the counts, 32 B key + a `Vec` header + 8/7 hash load — and are labelled judgement on the page; the index is `experiments/target-shape/results/peak.json` `summary.per_rung` (`tier: 1m`) `index_bytes` 7,242,760 over `items` 181,069 — a different crate and a different item count from the 1M mono tier, and the page says so | judgement (±2x) for the records; measured for the index | `python3 -c "import json;r=[x for x in json.load(open('experiments/target-shape/results/peak.json'))['summary']['per_rung'] if x['tier']=='1m'][0];print(r['index_bytes']/r['items'])"` |
| MW-16 | the note re-derives from its artifacts | `scripts/per_item_doc.py --check` — re-renders `docs/mono-per-item.md` from `split.json`, `cells-tier-1000000.json`, `cells-body.json`, `experiments/target-shape/results/peak.json`, `experiments/codegen-feed/results/feed.json` and `experiments/frontend-1m/store-1m.json` and compares it character for character; `harness/tests/test_mono_per_item.py` mutates one field of each of the six artifacts the page reads and requires the page to move, and refuses a zero census; `harness/tests/test_walk_shape.py` re-derives the reduction and requires a difference inside its spread to stop claiming | measured | `python3 experiments/mono-window/scripts/per_item_doc.py --check && python3 -m unittest harness.tests.test_mono_per_item harness.tests.test_walk_shape` |

### The runtime cost of the dialect — `experiments/generics-cost` (KRI-21, this PR)

The one experiment that was cited rather than committed for weeks: KRI-21 asked what polymorphic
generics cost at runtime, and `docs/e1-dictionary-cost.md` answered it. Its crate lived only in a
finished thread's worktree and the page only in the captain drive until #48 and #50; #48 committed
the crate, and #50 committed the page here, rendered by `experiments/generics-cost/report.py` from
the artifacts below. Its sessions are 2026-12-04's, on rustc 1.96.1, and both the page's check and
the directory README's run inside `harness/tests/test_generics_cost.py`, which `./busty selftest`
runs. **Every row below names a cell of that page and the artifact that renders it.**

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| GC-1 | the §3 table: `dyn` **1.54** / 1.50 / 1.27 / 1.44 and `dict` 1.48 / 1.40 / 1.40 / 1.36 on `A/full`; `dyn` 2.58 / 2.43 / 1.57 / 2.17 and `dict` **2.40** / 2.23 / 1.54 / 2.00 on `A/proc`; `B/mix` 0.99 / 1.00 and `B/thin` 1.03 / 1.03 | `results/summary.json` `ratios` (median, p25, p75, rounds), pooled by `results/analyse.py` from `results/raw.jsonl`; every cell recomputed from the rows by `derive.py` | measured (wall time, **not claimable on this host**: paired ratios only) | `python3 -c "import json;d=json.load(open('experiments/generics-cost/results/summary.json'))['ratios'];[print(k,round(v['median'],3),v['rounds']) for k,v in sorted(d.items())]"` |
| GC-2 | §4's control: `noinline` **1.43 [1.30, 1.54]** on `A/full` and **2.58 [2.38, 2.78]** on `A/proc`, against `dyn` 1.54 / 2.58 and `dict` 1.48 / 2.40 | same `ratios`, keys `A/full-ni/k0/noinline` (45 rounds) and `A/proc-ni/k0/noinline` (24) | measured (wall time, not claimable) | same command, those two keys |
| GC-3 | per-call medians: `A/full` mono **1.70–4.70 ms**, dyn 2.65–6.48, dict 2.54–6.66; `A/proc` mono **0.42–1.79**, dyn 1.05–2.90, dict 0.99–2.88; `B/mix` **11.12 ms** / 50k, `B/thin` **12.85 ms** / 200k. Per element at kind `sum`: 6.78 / 10.61 / 10.18 ns (full) and 1.68 / 4.22 / 3.95 ns (proc) | `results/raw.jsonl` per-call `ns` rows, median over every call divided by the stage's `n`; rendered as F3 by `derive.py` | measured (wall time, not claimable) | `python3 experiments/generics-cost/derive.py` (F3) |
| GC-4 | §5's RSS table: `A/full` 9.94 / 9.94 / 9.93 / **10.00**; `A/proc` 6.12 / 6.10 / 6.18 / **6.18**; `B/mix` 9.94 / 9.94 / 9.94; `B/thin` 20.52 / 20.59 / 20.58 — "identical across arms in every shape" | `results/raw.jsonl` `rss` records (`VmHWM`, kB / 1024), median into `summary.json` `rss_mb`; `derive.py` F8 sets the fresh run beside it | measured (RSS is claimable and exact on this host). **The arms' equality reproduces in every shape; shape B's absolute values do not** — `results/reproduce-2026-12-05/summary.json` has 8.52–8.58 MB for `B/mix` and 18.99–19.05 MB for `B/thin` — so the report marks those rows recorded (D-28) | `python3 -c "import json;d=json.load(open('experiments/generics-cost/results/summary.json'))['rss_mb'];print(d)"` |
| GC-5 | §5's code size: `only-mono1` **256,223 B**, `only-mono` 261,183, `only-mono16` 270,959, `only-dyn` 258,655, `only-dict` 258,559 → **1,653 B** for the first four instantiations and **982 B** for 2–16 | `results/generics-cost.json` `code_size` (one `size -A` per binary), re-checked against the binaries `reproduce.sh` rebuilds in `results/inspection.json` `text_bytes` — identical at rustc 1.96.1 | measured, and the build fingerprint | `python3 -c "import json;d=json.load(open('experiments/generics-cost/results/generics-cost.json'))['code_size'];[print(k,v['.text']) for k,v in d.items()]"` |
| GC-6 | §2: "a byte digest of the encoded string … 2.65e18 and 8.30e18 for the two codec stages" | `results/raw.jsonl` per-stage `digest`: `B/mix` 2,651,305,016,158,394,887 and `B/thin` 8,298,670,831,701,292,294, one value per stage across 44 and 65 calls | measured | `python3 -c "import json;[print(r['stage'],r['digest']) for r in map(json.loads,open('experiments/generics-cost/results/raw.jsonl')) if r['kind']=='timing' and r['digest']]"` |
| GC-7 | §2: "the fold checksum for `A` … 2.17e18 / **1.72e19** / 1.85e18 / 7.34e18 for the four pipeline kinds in the full phase", all arms agreeing | `results/inspection.json` `fold_sink` — 2,167,954,974,507,207,696 / 17,229,845,492,455,256,670 / 1,849,070,082,443,009,580 / 7,344,924,686,209,062,994, written by `reproduce.sh` from the binary it builds, one value per kind with `mono`/`dyn`/`dict` required to agree | measured — the `k1` figure had no artifact and was out by a decade before this PR (D-25) | `python3 -c "import json;print(json.load(open('experiments/generics-cost/results/inspection.json'))['fold_sink'])"` |
| GC-8 | §2's binary checks: "exactly **4** `full_mono` instantiations", "**14** indirect calls inside `full_dyn`", "`ni_mix` exists **once**", "**zero** SIMD instructions inside any pipeline function … the **2726** vector instructions each binary does contain are all outside them" | `results/inspection.json`: `full_mono_symbols` 4, `indirect_in_full_dyn` 14, `ni_mix_symbols` 1, `vector_inside_pipeline` 0 scanned across all five binaries, `vector_whole_binary` per binary — 2,724 / 2,726 / 2,724 / 2,726 / 2,726, so the sentence holds for three of the five and the row now names each | measured (deterministic at rustc 1.96.1; the gate exits 2 on any drift) | `python3 -c "import json;d=json.load(open('experiments/generics-cost/results/inspection.json'));print(d['full_mono_symbols'],d['indirect_in_full_dyn'],d['ni_mix_symbols'],d['vector_inside_pipeline'],d['vector_whole_binary'])"` |
| GC-9 | §1's host: rustc **1.96.1 (31fca3adb)**, LLVM **22.1.2**, kernel **7.2.15-4-omarchy**, i3-1005G1, `-Copt-level=3 -Clto=thin -Ccodegen-units=16`, `taskset -c 2`; §7's "the clock read 3.4 GHz … before and after every session" | kernel, cpu, profile and `freq_mhz_before` 3400 in `results/generics-cost.json` `host`; **LLVM 22.1.2 and the governor are only in `results/inspection.json`**, written by `reproduce.sh`; `freq_mhz_after` in the kept bench session is **630 MHz**, so "after every session" was wrong (D-27) | measured (host), corrected (the clock sentence) | `python3 -c "import json;d=json.load(open('experiments/generics-cost/results/inspection.json'));print(d['rustc'],d['llvm'],d['governor'],d['noise'])"` |
| GC-10 | "the matrix is the whole plan, and a run that measured nothing is not a run" | `reproduce.sh` exits 2 on a fingerprint mismatch (`.text` per binary, symbol and vector counts, fold checksums, codec digests) and 3 when `collect.py` writes no rows or the fresh run fails the two claim gates. Measured here: fingerprint section all `ok`, then a 7-round matrix in 9.5 s | measured | `cd experiments/generics-cost && ./reproduce.sh` |
| GC-11 | "every number in the README re-derives from the artifacts" | `experiments/generics-cost/derive.py --check` re-renders the block from `results/` and diffs it against the README; `--mutate` edits one published ratio and asserts the check fails; `harness/tests/test_generics_cost.py` runs both inside `./busty selftest`, and adds that a pooled ratio its rows do not give, and a missing artifact, are failures rather than skips | measured | `./busty selftest --json`, or `python3 -m unittest harness.tests.test_generics_cost -v` |
| GC-12 | §1's "load 1.0–5.7 … across sessions", §7's "one early session … put the same dispatch-only cell at 1.5× at load 1.85", and "15 device drops in 24 h" | the committed page's §7 says it plainly: "That session's log was never kept, so it is in no artifact here and ledger row GC-12 records it as unverified: it is a warning about the host, not a measurement"; the committed rows span `load1` 5.41–6.56, the kept bench session started at 1.70, and no artifact holds the 1.5× session or a drop count | **unverified** — and now disclosed in the page itself rather than only here; the fix, if one comes, is a session log, not a re-render | the page's §7 and `docs/e1-dictionary-cost.md` §Caveats |

### The 1M baseline — `experiments/1m-baseline` (#19, `dbbf70f`)

Not from the 2026-12-05 batch: it is the measurement that goes past the 500k CI ceiling, and §7's PG-1
and PG-3 quote two of its numbers. Its own page carries three more arm rows per tier, so it is here in
full rather than only through those two rows. Every figure is a `RESULT` line in a committed log; no
number on that page was measured more than once.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| BS-1 | the 1M arm table: `rlib` rep 1 and rep 2 **8,318.6 / 8,509.6**, `time_passes` **8,368.1**, `metadata` **5,165.9**, `obj` **7,505.4** MB, wall 163.15 / 167.64 / 161.07 / 60.48 / 154.10 s, artifacts 749,295,164 / 749,295,164 / 111,869,333 / 283,431,104 B | `logs/04-1m-rlib-rep1.log`, `04b-1m-rlib-rep2.log` and `03-1m-arms.log`, `RESULT` lines: `ru_maxrss_kb` 8,518,232 / 8,713,836 / 8,568,904 / 5,289,852 / 7,685,540 (kB ÷ 1024) — PG-1 is the rep pair, this row is the other three arms | measured | `python3 -c "import json,re;[print(f,d['arm'],round(d['ru_maxrss_kb']/1024,1),d['wall_s'],d.get('artifact_bytes')) for f in ('04-1m-rlib-rep1.log','04b-1m-rlib-rep2.log','03-1m-arms.log') for d in [json.loads(m) for m in re.findall(r'RESULT (\{.*)', open('experiments/1m-baseline/logs/'+f).read())]]"` |
| BS-2 | the 750k arm table: `rlib` **6,501.6 / 6,405.2**, `time_passes` **6,483.8**, `metadata` **3,919.6**, `obj` **5,770.5** MB, wall 128.69 / 127.53 / 111.72 / 51.46 / 107.94 s, artifacts 556,813,262 / 80,394,390 / 212,251,992 B | `logs/04-1m-rlib-rep1.log` and `04b-1m-rlib-rep2.log` (750k halves) and `logs/03-750k-arms.log`: `ru_maxrss_kb` 6,657,652 / 6,558,884 / 6,639,416 / 4,013,680 / 5,909,000 | measured | `python3 -c "import json,re;[print(f,d['arm'],round(d['ru_maxrss_kb']/1024,1),d['wall_s'],d.get('artifact_bytes')) for f in ('04-1m-rlib-rep1.log','04b-1m-rlib-rep2.log','03-750k-arms.log') for d in [json.loads(m) for m in re.findall(r'RESULT (\{.*)', open('experiments/1m-baseline/logs/'+f).read())] if d['ru_maxrss_kb'] < 7000000]"` |
| BS-3 | each spread is `(max − min) ÷ min` over that tier's two `rlib` reps: **195,604 kB ÷ 8,518,232 kB** at 1M (2.30%) and **98,768 kB ÷ 6,558,884 kB** at 750k (1.51%) | arithmetic on BS-1/BS-2: 195,604 ÷ 8,518,232 = 2.296% and 98,768 ÷ 6,558,884 = 1.506%; the old sentence used 8,518,232 at 1M but 6,657,652 at 750k and read 1.48%, two bases in one sentence (D-21) | measured (arithmetic), **one basis, printed on the page** — fixed in #41, rendered from the logs since #43 | `python3 -c "print(round(100*(8713836-8518232)/8518232,2), round(100*(6657652-6558884)/6558884,2))"` |
| BS-4 | the 500k CI comparison that used to sit beside the two spreads — **withdrawn from the page in #43**, which now prints no 500k figure at all | The removed clause read "— the same order as the **1.84%** spread the same instrument shows over three reps at 500k in CI"; the two triples that exist are PG-7's — `8ef61c4`: 5,115,776 / 5,147,804 / 5,147,712 kB (0.626% over the smaller; `cases.rlib.maxrss_kb` 5,147,712) and `dbbf70f`: 4,216,704 / 4,135,276 / 4,157,332 kB (1.969%; `maxrss_kb` 4,157,332). The `gate.json` behind them is not committed, so PG-7 is the artifact of record. The old clause's **1.84%** was in no artifact at all and is removed, not softened (D-20) | measured (via PG-7), **withdrawn in #43** — the two triples stay in PG-7 with their runs and operands | `sed -n '/^| PG-7/p' docs/claim-ledger.md` |
| BS-5 | "`-Z time-passes` reads **6,639,416 kB** at 750k and **8,568,904 kB** at 1M, which is inside the `rlib` reps' own spread at both tiers: against `rlib` rep 1 the flag moves the peak by −0.27% (6,639,416 kB on 6,657,652 kB) at 750k and +0.59% (8,568,904 kB on 8,518,232 kB) at 1M … the `rlib` artifact is byte-identical with and without the flag (556,813,262 B at 750k, 749,295,164 B at 1M)" | 6,483.8 vs 6,501.6 = −0.274% and 8,368.1 vs 8,318.6 = +0.595%, both against `rlib` rep 1; the same reading against rep 2 is +1.23% at 750k and −1.66% at 1M, so the agreement is bounded by the rep spread (1.51% / 2.30%) and not by 1%. `artifact_bytes` 556,813,262 in both 750k arms and 749,295,164 in both 1M arms | measured, **basis and bound named since #41, rendered from the logs since #43** | `python3 -c "print(round(100*(6483.8-6501.6)/6501.6,2), round(100*(8368.1-8318.6)/8318.6,2), round(100*(6483.8-6405.2)/6405.2,2), round(100*(8368.1-8509.6)/8509.6,2))"` |
| BS-6 | "the 1M peak is quoted as **8,318.6–8,509.6 MB, never as a single draw**" | PG-1's two `RESULT` lines — this is the page's quoting rule and PG-1 is its instance; the ledger's own PG-6 uses the same pair | measured | `grep -h RESULT experiments/1m-baseline/logs/04-1m-rlib-rep1.log experiments/1m-baseline/logs/04b-1m-rlib-rep2.log` |
| BS-7 | the fixture fingerprints: 1M **8,570 files / 25,541,624 B / `df8d6375…` / tree `cc9105bc…`**, 750k **6,429 / 19,133,260 B / `838076db…` / tree `34d1a6a5…`** | README's fingerprint table over `logs/02-fixture-fingerprints.log`; PG-3 re-renders the 1M tree digest on this device and the page notes the `1m`-named render's shorter header line without quoting a byte count (no log in that directory carries the CI render) | measured | `cat experiments/1m-baseline/logs/02-fixture-fingerprints.log` |

**One cross-experiment number needs its own label.** The plan's floor row "one codegen unit's IR, if a
unit is a whole CGU | **~122 MB** (= 1,955.8 / 16)" is arithmetic on CG-2 (1,955.8 ÷ 16 = 122.2), not a
measured per-CGU peak. It is labelled as arithmetic where it stands (BUST-2's plan); it is recorded
here and not edited there.

### The per-item typechecking note — `docs/typeck-per-item.md` (this PR)

A design note, not a measurement: every figure in it is either re-read from an artifact named below
or labelled judgement. Its gate is `harness/tests/test_typeck_per_item.py`, which re-derives each row
from `split.json`, the typeck-window cells, `map.json`, the flat-store's 1M rows and the codegen feed,
and fails on one edited figure (ten mutations are checked).

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| PI-1 | the typeck window at 1M is **659.4 MB**, of which `coherence_checking` is **42.0%** → **276.9 MB** | `frontend-1m/map.json` `slopes[…].mb_by_lines.1000000` and `typeck-window/split.json` `composition[0]` / `attribution_1m.parts[0]` | measured at 100k, share carried to 1M (the note says carried) | `python3 -m unittest harness.tests.test_typeck_per_item` |
| PI-2 | coherence's own growth at 50k / 100k / 250k is **28.64 / 49.65 / 121.56 MiB** | `cells/50k-base-nt.json` (no-trim), `100k-base-nt.json` (no-trim), `250k-base.json` (default) — `coherence_checking`'s `rss_start..rss_end`, median over reps | measured (device, `noise.level: busy`) | same test, `rungs()` |
| PI-3 | those rungs hold **1,592 / 3,192 / 7,992** items, each with one `impl Kernel`; the tier at 1M carries **31,920** impls and the store's real 1M ingest counts **31,986** | the cells' `gen.counts.bodies`; the impl counts re-counted in the generated trees (3,194/1,594/7,994 with each crate's prelude impls); `harness/tests/fixtures/claims/real-source.json` `points[1m].counts.impls` | measured (counted); 31,920 is **carried** ten times from the 100k rung | `grep -c '^impl'` on a generated `bench/fixture/100k` |
| PI-4 | growth per impl is **18.4 / 15.9 / 15.6 kB** | PI-2 ÷ PI-3 | derived | same test |
| PI-5 | coherence at 1M: **471.2 MB** by a fit through PI-2 in impls, **299.3 MB** rescaled by the **1.574×** the same 250k crate reads above the map's 250k (283.23 vs 179.9 MiB), held out at 250k to **−7.3%** | `split.json` `ladder` for the 1.574×; the fit is on PI-2 | **extrapolated** — no rung above 250k was measured on the device | same test, `fit()` |
| PI-6 | the crate-wide retained set is **3.3 MB** smallest (R1-R3) and **7.2-9.1 MB** in rustc's shapes (R1-R5) at 1M; at the ±2× ceiling 6.6 and 18.2 | none — layout arithmetic on PI-3's 31,920 impls: the note publishes the bytes per impl (84 + 12 + 8, then 120 and 0-60) and the rows are `impls × bytes` | **judgement**, ±2×, **and the band is stated with its consequences** in the note; the gate recomputes the MB from the published bytes per impl | the note's §2 table |
| PI-7 | the floor is **6.7-12.5 MB** live = PI-6 + the store's **3.41 MB** `types` row, i.e. **1.0-1.9%** of PI-1 at the centre and **3.3%** at the ±2× ceiling | PI-6 and `real-source.json` `points[1m].type_arena_bytes` | judgement + measured, and the note says which term is which | same test |
| PI-8 | **118.73 MB** ingest+lower composed at 1M on the device (113.230 MiB), leaving **31.27 MB** of the 150 MB target before any per-item feed or crate-wide index; the composed pipeline at 1M reads **179.72 MB** with one reused LLVM context and **152.35 MB** with a fresh context per item | 113.230 MiB and the two composed peaks in `experiments/pipeline/results/pipeline.json` (`summary.per_rung` tier `1m`, `arms.join.ingest_mib`, `arms.join.composed_mib`, `arms.join-fresh.composed_mib`), converted at 1.048576 MB/MiB; the store's 84.10 MB from `real-source.json` `points[1m]` | measured rows + derived subtractions, one basis; the withdrawn `149.34 / 0.66` row subtracted a 250k feed peak from a 1M budget and mixed arena bytes with a composed peak | `python3 -m unittest harness.tests.test_typeck_per_item harness.tests.test_pipeline_claims` |
| PI-9 | a retained type costs **54.5 B** as an interned record against **3.11 kB per instantiation** in the window — **57×** | 54.5 B: the flat-store's `bytes` test at 1M (ledger §1); 3.11 kB: `split.json` `per_unit.per_instantiation.kb_per_unit` | measured both, different objects; the note uses the second only as an upper bound | `python3 -c "import json;print(json.load(open('experiments/typeck-window/split.json'))['per_unit']['per_instantiation'])"` |
| PI-10 | closed by measurement: the 1M budget line is PI-8 — the composed pipeline at 1M reads **179.72 MB** with one reused LLVM context and **152.35 MB** with a fresh context per item against **118.73 MB** of ingest+lower and the 150 MB target | `experiments/pipeline/results/pipeline.json` (`summary.per_rung` tier `1m`, `arms.join` / `arms.join-fresh` / `arms.join.ingest_mib`) | measured; the row this one replaces (front half 93.3 MiB on the Colab runtime, feed unmeasured) is withdrawn — that front half is a different process on a different host and carries no LLVM | `python3 -m unittest harness.tests.test_typeck_per_item harness.tests.test_pipeline_claims` |

### The codegen feed — `experiments/codegen-feed` (#44, `16e364bf`)

One bundle item at a time into LLVM 23.1.3: the feed's peak against the batch arm's, on two device rungs
(100k, 250k; `poopmachine`, one rep each). The 1M rung was attempted on the free Colab runtime, whose
image is LLVM 20.1.2, and the session was reclaimed before it wrote an artifact — the page's rungs
note says **"no 1M number is claimed here"** and its closing "Not a 1M result" section says the same,
which is the limit the row below records.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| CF-1 | the rung table at 100k / 250k: feed **56.5 / 62.2 MiB**, fresh context **55.1 / 56.0**, batch **162.2 / 325.8**, empty context 28.0, feed − floor **3.9 / 9.5**, batch / feed **2.87 / 5.24** | `results/feed.json` `summary.per_rung`: `feed_peak_mib` 56.535 / 62.219, `batch_peak_mib` 162.156 / 325.758, `batch_over_feed` 2.868 / 5.236; the fresh-context and empty-context columns are in the same rung's arms | measured | `python3 -c "import json;[print(r['tier'],r['feed_peak_mib'],r['batch_peak_mib'],r['batch_over_feed']) for r in json.load(open('experiments/codegen-feed/results/feed.json'))['summary']['per_rung']]"` |
| CF-2 | the slopes: feed, one context **0.2092 MiB per 1,000 items**; fresh context **0.033**; batch **6.021** — over 100k and 250k, one basis | `summary.slopes`: least squares over `(items, peak MiB)` at two rungs, `mib_per_kitem` 0.2092 / 0.033 / 6.021, `max_abs_residual_mib` 0.0 (two points define the line, so the zero residual is a property of the fit, not evidence about it) | **fit** — two rungs, no third to hold out | `python3 -c "import json;print(json.load(open('experiments/codegen-feed/results/feed.json'))['summary']['slopes'])"` |
| CF-3 | "batch is **28.8x** the reused-context slope and **182x** the fresh-context one" | 6.021 / 0.2092 = 28.78; 6.021 / 0.033 = 182.5 | measured (arithmetic on CF-2) | `python3 -c "print(round(6.021/0.2092,1), round(6.021/0.033,0))"` |
| CF-4 | the 250k stage table (init / read / decode / build / verify / opt / emit / drop): feed **26.9 … 61.6**, batch **23.1 … 326.0** | `results/feed.json`: each rung's arms carry a 1 ms `VmRSS` series and the per-stage maximum; `ru_maxrss` is recorded beside it and never used as the basis | measured | `python3 -c "import json;r=json.load(open('experiments/codegen-feed/results/feed.json'))['summary']['per_rung'][1];print(r['feed_stage_peak_mib'],r['batch_stage_peak_mib'])"` |
| CF-5 | "the 1M rung … is therefore **not in the table**, and **no 1M number is claimed here**" | README §"Basis"/"Rungs" and §"Not a 1M result"; the artifact's `fixtures` and `summary.per_rung` hold two rungs and no third | measured (the limit is stated, and it is the one this page's numbers must not be carried past) | `grep -c "no 1M number is claimed" experiments/codegen-feed/README.md` |
| CF-6 | the block re-derives, and a figure that moves is caught | `scripts/check_render.py --mutate` — ran here: `{"ok": true, "problems": [], "mutations": {"block_caught": 56, "block_missed": 0, "prose_caught": 8, "prose_missed": 0}}`; it re-renders the block from `feed.json` and mutates the block's figures and the prose's | measured | `python3 experiments/codegen-feed/scripts/check_render.py --mutate` |


### The blanket-impl case — `experiments/typeck-blanket` (#51, `19dcb7f7`)

The one shape `docs/typeck-per-item.md` §2 said its ladder could not price: a trait with a **blanket
impl**, so every concrete impl of it is a candidate pair for E0119. Three arms per rung (`nb` no blanket,
`bl` blanket, `blx` blanket plus a conflicting pair), windows are `coherence_checking`'s own RSS boundary
pair on a no-trim allocator — four rounds per device rung, one per Colab rung.
| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| TB-1 | the blanket impl adds **+6.51 to +14.51 MiB** to `coherence_checking`'s window, and the term does not grow as the pair count rises tenfold | `experiments/typeck-blanket/artifact.json` `ladder[].pair_term_mib` (paired per round; 4 rounds per device rung, 1 per Colab rung) | measured, `noise.level: busy` on the device — and it leaves `docs/typeck-per-item.md`'s retained floor (6.7–12.5 MB) where it is: the pair term is **transient work inside the coherence window**, and being flat in pair count (0.60× over 9.99× pairs) it cannot be retained growth the floor counts. The note says the same in words ("a few megabytes that do not scale with the impls"), so the floor does not move | `python3 -m unittest harness.tests.test_typeck_blanket` |
| TB-2 | `pairs` equals the concrete impl count at every rung, **4,336 to 86,632**; `nb`, whose blanket impl is for a trait nothing implements, has none | the same `ladder[].pairs` / `concrete_impls` | measured (counted at generation) | same test, `test_the_pair_counts_are_the_crate_s_impls` |
| TB-3 | the 1M rung's pair term reverses sign (**-214.76 MiB**) and the rung is excluded from the fit, printed with its reason | `ladder[5]` `claimable: false`, `excluded_because` | measured, not used — a window that is not well-conditioned at 6.3 GB on a 12.7 GB VM | same test, `test_the_pair_term_does_not_track_the_pair_count` |
| TB-4 | a `SimplifiedType` index costs **1.15 MB** at 1M (16 B key + 8 B impl, 1.5x capacity) and a per-trait sorted `Vec<DefId>` **0.26 MB**, both inside R1's 2.7 MB; a head index prunes **0** blanket pairs | `artifact.json` `index` | judgement, layout arithmetic (±2x, the same band the note carries) | `python3 -c "import json;print(json.load(open('experiments/typeck-blanket/artifact.json'))['index'])"` |
| TB-5 | `blx` emits **one E0119 per concrete impl** in every round (4,336 / 8,664 / 12,992 / 21,656) | `cells/*-blx-*` `e0119_per_rep`; the sweep refuses the cell otherwise | measured | same test, `test_blx_emitted_one_e0119_per_concrete_impl_every_round` |
| TB-6 | the three arms at a rung are one crate but for `src/prelude.rs`: the prelude-free digest is the same bytes in all three | `cells[].code_sha256` (identical), `prelude_sha256` and `tree_digest` (distinct) | measured (digests recorded at generation) | same test, `test_the_arms_at_a_rung_are_one_crate_but_the_prelude` |


### `experiments/denominator` — the denominator for the 10x bar (2026-12-06)

The ruler the compiler programme is measured against: what rustc costs, as a
process, on the fixture ladder and on `kridaydave/blueline`. Every block on that
page is rendered from `results/denominator.json`, each peak must equal the
maximum of the 10 ms curve the artifact names, and a number in the prose that no
block publishes fails `test_denominator` inside `./busty selftest`.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| DN-1 | "blueline at `aeb21c7`, `Cargo.lock` sha256 `18ca91c2…`" | `results/denominator.json` `pin` | measured (the sha is read, not typed) | `python3 -c "import json;print(json.load(open('experiments/denominator/results/denominator.json'))['pin'])"` |
| DN-2 | ladder peaks at 10k/50k/100k/250k: tree PSS **208.6 / 634.0 / 1048.7 / 2231.4 MiB** (ΣVmHWM 211.3 / 641.5 / 1059.2 / 2232.6) | `rungs[]` where `kind == "fixture"`, `peaks.tree_pss_kb` / `peaks.sum_vmhwm_kb`, each equal to its curve's maximum | measured | `./experiments/denominator/scripts/measure.py check` |
| DN-3 | "**8.34 MiB/kLOC**, b = 179.9 MiB, max residual **25.9%** over 4 measured rows" | `README` block `ladder`; `slope()` over the measured rungs only, residual printed per row | measured (fit; the residual is printed because the 10k rung is floor-dominated) | `python3 experiments/denominator/scripts/measure.py render` |
| DN-4 | blueline dev **1095.1 MiB** tree PSS / **1406.0** ΣVmHWM; release **1091.2** / **1396.5**; `wait4` maxrss 688 / 725 MiB | `rungs[]` where `kind == "cargo"`: `peaks.tree_pss_kb`, `peaks.sum_vmhwm_kb`, `ru_maxrss_kb`; the sampler's largest process (`single_process.kb` 701,309 / 737,613) is **3.3 / 4.9 MiB** under `wait4` (704,680 / 742,688) | measured | `python3 -c "import json;[print(r['id'],r['ru_maxrss_kb'],r['single_process']['kb']) for r in json.load(open('experiments/denominator/results/denominator.json'))['rungs'] if r['kind']=='cargo']"` |
| DN-5 | "the widest single process at the peak is `cc1` on both arms" | `rungs[].peaks.at_pss.top` (`comm: cc1`) | measured | `python3 -c "import json;[print(r['id'],r['peaks']['at_pss']['top']) for r in json.load(open('experiments/denominator/results/denominator.json'))['rungs']]"` |
| DN-6 | "202 packages in `Cargo.lock`, 24 direct deps, 155 crates from 159 rustc units" | `rungs[].deps` and `rungs[].rustc` | measured | same artifact |
| DN-7 | "`target/` 367.3 / 315.2 MiB, `.rlib` 184.7 / 162.5, `.rmeta` 80.0 / 87.4" | `rungs[].bytes` | measured | same artifact |
| DN-8 | "per-crate peaks do not sum to the build peak" — **24,507.6 MiB** of dev crate peaks (25,095,824 kB, 155 crates) against a 1095.1 MiB build | `rungs[].rustc.crate_peak_sum_kb` against `peaks.tree_pss_kb` | measured (both operands on the row) | `python3 -c "import json;[print(r['id'],r['rustc']['crate_peak_sum_kb']) for r in json.load(open('experiments/denominator/results/denominator.json'))['rungs'] if r['kind']=='cargo']"` |
| DN-10 | CI ladder, 500k and 1m: tree PSS **4,397.9 / 8,223.0 MiB** (ΣVmHWM 4,401.3 / 8,323.1) on a 16-core EPYC runner with 15.6 GiB, `noise.level` quiet; the six-row CI fit is 7.98 MiB/kLOC with a 32.6% max residual, printed on the page | `rungs[]` where `host == "ci"`; per-host fits in the `ladder` block | measured | `python3 -c "import json;[print(r['id'],r['derived']['tree_pss_mib']) for r in json.load(open('experiments/denominator/results/denominator.json'))['rungs'] if r['host']=='ci']"` |
| DN-11 | "A **ladder** row repeats to a couple of percent; a **whole-crate** row does not — CI's two readings of blueline's dev arm are 1180.3 and 985.1 MiB" | `rungs[].prior` — every earlier reading of that host and rung, printed in the `prior readings` column | measured (both readings are in the artifact) | `python3 -c "import json;[print(r['id'],r['host'],r['derived']['tree_pss_mib'],[p['tree_pss_mib'] for p in r.get('prior') or []]) for r in json.load(open('experiments/denominator/results/denominator.json'))['rungs']]"` |
| DN-9 | "the gate fails on an edited figure, an artifact peak its curve cannot contain, an empty artifact, a cached `derived`/`fits` field that drifted, zero measured crates, a rung below its output floor, and a moved pin" | `harness/tests/test_denominator.py`, inside `./busty selftest` | measured — each mutation was run and caught, on the artifacts each test names | `./busty selftest` |

## 7. Programme numbers quoted outside the repo

These are the numbers Kriday is shown. Only PG-4 (as 87.05 / 114.82 MB) now appears in a README; the rest are programme figures outside the docs this ledger covers.

| # | Claim as worded | Artifact | Status | What would verify it |
|---|---|---|---|---|
| PG-1 | rustc at 1M lines peaks **8,318.6–8,509.6 MB** (`ru_maxrss` 8,518,232 / 8,713,836 kB, exit 0 both) | **in-repo since #19**: `experiments/1m-baseline/logs/04-1m-rlib-rep1.log`, `04b-1m-rlib-rep2.log` @ `dbbf70f`; `reproduce.sh` re-renders the fixture and exits 2 on a digest mismatch | **measured** (was branch-only) | `grep -h RESULT experiments/1m-baseline/logs/04-1m-rlib-rep1.log experiments/1m-baseline/logs/04b-1m-rlib-rep2.log` |
| PG-2 | "the 10× bar at 1M is ~832–851 MB" | 8,318.6 / 10 and 8,509.6 / 10 → **831.9–851.0 MB** | derived (arithmetic on PG-1) | same |
| PG-3 | 1M fixture is the repository's generator, byte-identical on both machines (8,570 files, 1,000,000 lines, 25,541,624 B, tree `cc9105bc…`) | re-rendered **on this device** during the audit: 8,570 files, 1,000,000 lines, tree `cc9105bc391c117fd3d42b92220c75a85f1c2c63ce28d88e0892d53d6b37b816`; the committed README records that its own ingest sees 25,541,619 B because of one generated header line (its §"the generated header line and nothing else") | measured | `python3 scripts/gen_fixture.py --lines 1000000 --out /tmp/f1m && cd /tmp/f1m && find . -name '*.rs' > /tmp/l && LC_ALL=C sort /tmp/l -o /tmp/l && xargs sha256sum < /tmp/l > /tmp/h && sha256sum /tmp/h` |
| PG-4 | "flat store at 1M is **119–130 MB**" | **withdrawn.** At `dbbf70f` the tier rung is measured in **arena bytes**: **87.05 / 87.45 MB** scaled (model / measured metadata basis) and **114.43 / 114.82 MB** with a path row per node, 4,972,031 HIR nodes over 8,570 files — run 47497980635, artifact `busty-memory-dbbf70f…`, `memory/tier/real-source.json`, `verdict.fits.tier`. The row moved **86.22 → 87.05 MB** when #18 gave each body its own span (bodies 47.0 → 49.0 MB in the 1M synthetic test) | **withdrawn — replaced by the measured 87.05 / 114.82 MB** (119.42 MB was a path-row fit at `e05bc5b`; 130.65 MB was the pre-#14 total at `57e9452`) | `python3 -c "import json;d=json.load(open('/tmp/m/memory/real/real-source.json'));[print(s['shape'],s['basis'],s['total_mb'],s['total_live_mb']) for s in d['verdict']['fits']['tier']['scaled']+d['verdict']['fits']['tier']['unscaled']]"` |
| PG-5 | "honest current ratio **45–55×**, storage only" | **withdrawn, not merely unverified.** It came from the extrapolated ladder that #16 (`8ef61c4`) replaced with a measured rung; no artifact reproduces it. The artifact-backed ratios are PG-6 | **withdrawn** | — |
| PG-6 | **the memory claim: store *process peak* ÷ rustc's *process peak*, MiB both sides** | **store side** (`store-peak/peak.json`, `ru_maxrss` from `wait4`, two reps, this host): **201.774 MiB path-row, 155.990 MiB folded** (was 220.76 / 168.565 before the HIR node was packed, §12). **rustc side**, plain `ru_maxrss` at 1M, no instrument: **8,318.6–8,509.6 MiB** (Colab, two reps, #19); **8,354.4–8,688.7 MB at 4 threads** and **8,509.5–8,614.6 MB at 2 threads** (`codegen-1m/evidence/plain-1m.json`). Ratio: **41.2–42.2× path-row and 53.3–54.6× folded** against the Colab pair, re-derived; the 4-thread and 2-thread pairings are **carried**: each divided the same rustc peaks by the store peak, so scaling the previous audit's 37.8–39.4× / 49.6–51.5× and 38.5–39.0× / 50.5–51.1× by the store peak alone gives **41.4–43.1× / 53.6–55.7×** and **42.1–42.7× / 54.6–55.2×**, arithmetic on the old pairing and not a re-derivation. **Store only — no type-checking or codegen** | **measured on both sides** for the Colab pair, carried for the other two — this is the like-for-like claim, and it replaces the arena-basis numbers as the memory statement | `python3 -c "lo,hi=8318.6,8509.6;[print(round(lo/p,1),round(hi/p,1)) for p in (155.99,201.774)]"` |
| PG-6a | **pairing rules for PG-6.** Both operands are process peaks of the whole process (store: ingest + a query pass; rustc: the whole compile). rustc's denominators are the **plain** arms; the `-Ztime-passes` arm (9,655.2 MB) carries **+13.3% instrument** (CG-4) and must never be a denominator. The store side does *more* than its ingest (`--query` resolves 181,069 defs and bounds 4,972,031 spans), so it is conservative. Hosts and thread shapes differ — the store run is one process, rustc's closest shape is its 2-thread arm — so the number is a reference range, not a same-host paired delta | `peak.json`, `plain-1m.json`, `1m.json` control | measured | the three artifacts above |
| PG-6b | **the older ratios, now labelled for what they are: *arena bytes* ÷ rustc's process peak** | arena rows are decimal MB, so each is ÷ 1.048576 first: scaled reserved 87.45 MB = **83.40 MiB → 99.7–102.0×** (model basis 87.05 MB → 100.2–102.5×); scaled live 83.57 MB = **79.70 MiB → 104.4–106.8×**; path-per-row reserved 114.82 MB = **109.50 MiB → 76.0–77.7×**; path live 110.94 MB = **105.80 MiB → 78.6–80.4×**. These are **arena bytes against a process peak**, not peak against peak, and must never be quoted as the memory claim | measured, but **not like-for-like** — PG-6 is the claim; this row exists so the published arena rows stay traceable | `python3 -c "lo,hi=8318.6,8509.6;[print(round(lo/(mb*1e6/2**20),1),round(hi/(mb*1e6/2**20),1)) for mb in (87.45,87.05,83.57,114.82,110.94)]"` |
| PG-7 | "500k CI peak 5,015.6 MB" | **Explained: host shape, not code.** Run 47384348386 (`8ef61c4`): `gate.json` `cases.rlib.maxrss_kb` 5,147,712 kB = **5,027.1 MB**, on **2 vCPU / 8,122,952 kB**, `AMD EPYC 9V45`. Run 47497980635 (`dbbf70f`): 4,157,332 kB = **4,059.9 MB**, on **4 vCPU / 16,367,500 kB**, `AMD EPYC 9V74`. Everything the compiler was given is identical — rustc 1.100.1 / LLVM 23.1.5, fixture `sha256 20524a3e…` (4,287 files, 500,000 lines), the same command line, the same 379,947,572-byte rlib — and the extra memory is in no pass: at `8ef61c4` the tree peak (4,971.6 MB) sits **above every pass row** (`peak_above_all_rows: true`, 6 samples over 1.5 s, 122.2 MB GAP); at `dbbf70f` it sits inside `codegen_crate` with a 0.0 MB gap. Within a head the reps agree to 0.6% and 2% (5,115,776 / 5,147,804 / 5,147,712 kB vs 4,216,704 / 4,135,276 / 4,157,332 kB). **A 500k delta is only claimable same-host and paired.** The 4,095.6 vs 4,059.9 MB inside `dbbf70f` is not a defect: 4,095.6 is `record.peak_mb`, the max across that tier's cases (the `time_passes` arm, 4,193,860 kB), and 4,059.9 is the `rlib` arm's median; the decline sentence names neither arm, which is what made it read as a contradiction | measured, host-dependent | `python3 -c "import json;g=json.load(open('/tmp/m/memory/gate.json'));t=[x for x in g['tiers'] if x['tier']=='500k'][0];print(t['peak_mb'],{k:v['maxrss_kb'] for k,v in t['cases'].items()})"` |
| PG-8 | the rustc 1M tier is declined on a CI runner | run 47497980635 `memory/gate.json` `declined.1m`: "projected 7965.3 MB from the measured 4095.6 MB at 500000 lines, above the 5500 MB ceiling" (`8ef61c4` projected 9924.8 MB). The measured Colab figure (PG-1) is 8,318.6–8,509.6 MB, so the projection is 16.6–19.3% high — the verdict (does not fit 5.5 GB) is right, the size it argues for is not | measured | same |
| PG-9 | **`K`, the per-worker memory of one codegen pool**: "K is 4.96 on the only reading the instrument will defend, n\* = 23.9 > 16, and the feed saves 0" (M6, `reports/m6-k.md` in the Busting Bro drive) | CI run **47332397061** at head `6a505fc`, artifact `busty-memory-d3c79d94…` (id 15840072582), `memory/summary.md` §"the pool (100k, 16 codegen units, 1/2/4 workers)": peaks **1113.2 / 1156.3 / 1088.0 MB** at `-Zthreads=1,2,4`, `/bin/true` 42.2 MB, empty pool (`rustc --version`) 26.6 MB, one codegen unit's MIR share **41.138 MB** (`X` = 684.844 MB at `codegen_crate` start); **standalone 245.362 MB per worker → `K` 4.964, `n*` = W(1 + K) = 4 × 5.964 = 23.86** against rustc's default 16 codegen units; the marginal is **−8.409 MB** per worker, inside the **59.703 MB** rep spread of the same run's 4-worker arm (the spread across the three worker peaks is 68.29 MB), so it cannot decide and the plan falls back to the standalone bound. MB is kB/1024 (MiB) throughout, the unit `busty stats` prints | **measured** (CI artifact; supersedes FB-4's extrapolated `K ≈ 4.3`, which stays as the README's own derivation) | `gh run download 47332397061 -R kridaydave/bustycom -n busty-memory-d3c79d94200f97bbbb91daa4141a47a04e7df607 && sed -n '/the pool/,/decided/p' memory/summary.md` |

**No storage result on master is a compiler result.** Every store figure here is arenas only — no
type-checking, no MIR, no codegen. The equivalence gate (#18) now exists and passes its own null test
(§5), but it has only ever compared rustc to rustc or to nightly; it has not been run against the
store, which is not a compiler.

## 8. Defects found

| # | Where | What | Disposition |
|---|---|---|---|
| D-1 | `experiments/flat-store/README.md` | "with a path row per node 114.05 MB … **over by -35.95**" — the sign was computed into the text; 150 − 114.05 is *under* by 35.95 | **fixed on master at `8ef61c4`**: the generator derives the sign and the block re-renders (`check_claims.py` exit 0) |
| D-2 | same | "the budget is met at the real-source density and **missed at the tier density**" — the artifact had both fits under 150 MB | **fixed on master at `8ef61c4`**; the block now reads "under the 150 MB budget by 36.02" |
| D-3 | same | "`memory-tier` … **stays red** until that shape is fixed" — the artifact said `ok_tier: true`; `#16` moved the tier gate into the required `memory` job | was **fixed at `8ef61c4`**, **came back at `dbbf70f`** in the paragraph above the markers — see D-10 |
| D-4 | `experiments/flat-bundle/README.md` | "39 MB … against a `~9 MB` MIR share is `K ≈ 4.3`": 39/9 is `1+K`, not `K` | **fixed at `dbbf70f`**: now "39 MB per module over the 7.4 MB MIR share is `1 + K = 39 / 7.4 ≈ 5.3`, so `K ≈ 4.3`" |
| D-5 | `experiments/flat-bundle/README.md` | "this stand-in measures `K ≈ 0.4`" — no artifact in the repo, and the m5 report read `0.88×` / "`K ≈ 0`" for the same code | **fixed at `dbbf70f`**: the README now says `K ≈ 0` and cites `results/sweep-raw.json`, which is committed and reproduces `[1.0, 0.998, 0.998, 1.0, 1.0, 1.0]` |
| D-6 | `README.md` | "a tenth of every hello and mid peak we have measured (67.7-206.6 MB)" — the artifact minimum is **51.7 MB** (`hello_compile/emit_dep_info`); 67.7 is `hello/emit_metadata`, the smallest *default-flag* peak | **corrected at #20** to 51.7-206.6 MB (the floor argument is unaffected: a tenth of 51.7 MB is still under the 30.4 MB floor). The sentence itself left with #52's README rewrite; the artifact reading stands (RD-21) |
| D-7 | PR #19 `experiments/1m-baseline/README.md` | "8,713,836 kB ÷ 1024 is **8,510.6 MB**" — it is **8,509.6 MB** | **fixed before merge**: `dbbf70f` prints 8,509.6 MB, and the bar reads 831.9–851.0 MB |
| D-8 | §7 PG-5 | the 45–55× ratio had no artifact and is withdrawn by #16 (`8ef61c4`); do not quote it | record only; PG-6 carries the replacement |
| D-9 | `experiments/flat-store/README.md` | every fit was graded against the 150 MB target without saying that the target is ~5.5× stricter than the 831.9–851.0 MB bar a 10× goal sets | **fixed at `dbbf70f`**: a new section states the target, the bar and the 5.5–5.7× relation |
| D-10 | `experiments/flat-store/README.md` | the paragraph above the claims block said `ok_tier` is "enforced by the separate `memory-tier` job … and it is red while that shape is over". No `memory-tier` job exists (jobs: selftest, memory, codegen, coverage, benchmark) and `ok_tier` is `true`; the block's gate table says "the tier step in the `memory` job … ok" | **fixed in this change**: the paragraph now reads "a step inside that same job that regrades the artifact it has just written, not by a job of its own", with the free-plan reason; `check_claims.py` still exits 0 |
| D-11 | `experiments/flat-store/README.md` | "cargo test — **73 tests**, ~2 s"; the suite runs **84 passed, 1 ignored** at `dbbf70f` (#18 added the roundtrip suites) | **fixed in this change**: "84 tests" |
| D-12 | §7 PG-6 | the published ratios divided the store's **arena bytes** by rustc's **process peak** — different scopes, so the number was not like-for-like | **fixed at `2066872`**: #22 measured the store's own process peak (168.565 / 220.76 MiB), PG-6 is now peak-against-peak, and PG-6b keeps the arena numbers labelled as arena bytes |
| D-13 | `experiments/frontend-1m/capture-cut-500k.json` and `scripts/capture_cut.py` | the field `whole.codegen_rows` read **2**, while `map.json`'s `codegen_rows_in_table` is **4** at every rung and the README says 4. Both were right: `capture_cut.py` counted only `codegen_crate` and `codegen_to_LLVM_IR`, while the map counts those plus `LLVM_passes` and `finish_ongoing_codegen` | **fixed in this change** — one name per pattern set. `codegen_rows_in_table` is now the map's set under the map's own name, and `codegen_boundary_rows` is the two-row set the window reads; the artifact also carries the `patterns` lists, and `capture_cut.py` exits 2 on a table that parses to no rows. Re-derived by re-running the script on the run's own table (CI 47497980635, downloaded, `sha256 8089fd1c…` matches): whole = 228,548 rows, **4** in-table and **2** boundary; captured = 44,947 rows, 0 of each. `test_frontend_map` pins that the two counts diverge on a table with `LLVM_passes` in it and that the capture's `codegen_rows_in_table` equals the map's 500k rung (4 at every rung in `map.json`, 4 in the capture's whole table, 2 boundary). **Re-derived here, independently of the change's own note:** the run's table was downloaded (CI 47497980635, `stderr_full_rep1.txt`, 20,334,402 B, `sha256 8089fd1c…`), `capture_cut.py` was re-run on it, and its output is **equal to the committed `capture-cut-500k.json`** — whole 228,548 rows / 4 / 2, capture 44,947 / 0 / 0, `defect_visible: true`. The script exits 2 on a table that parses to no rows (checked with a one-line input) |
| D-14 | `experiments/codegen-1m/README.md` and `scripts/codegen_split.py`'s `render_claims` | "the 16-way split's duplication is **53.1%** of the increment (**1,955.8 MB of 3,574.6 MB**)": the 53.1% is 1,955.8 ÷ 3,685.5 MB, the CGU-16 **one-worker** IR increment; 1,955.8 ÷ 3,574.6 (the four-worker increment in the parenthetical) is **54.7%** | **fixed in this change** — the column is now "CGU-split share of the 1-worker increment" and every cell prints numerator and denominator (`1955.8 MB of 3685.5 MB (53.1%)`), rendered by `render_claims` from `duplication.split_cost_mb` and `duplication.cgu16_ir_increment_kb`; the prose names 3,685.5 MB as the share's denominator and 3,574.6 MB as the four-worker arm's, and the 54.7% is **dropped** because it pairs one arm's cost with another arm's increment. The same pairing was wrong at 500k (55.6% is of 1,899.5 MB, not of the 1,881.0 MB column) and 250k (58.1% of 1,023.0 MB, not 801.8 MB), so the fix is column-wide; those numbers re-check from the evidence here (500k: 1,945,056 kB = 1,899.5 MB and 1,926,112 kB = 1,881.0 MB, 1,055.7 ÷ 1,899.5 = 55.6%; 250k: 1,047,556 kB = 1,023.0 MB and 821,000 kB = 801.8 MB, 594.5 ÷ 1,023.0 = 58.1%). `check_codegen_claims.py` exits 0; a new test asserts the rendered denominator is `cgu16_ir_increment_kb` and not `ir_build_increment_kb`; and the prose sentence is now gated too — `prose_problems` reads its two denominators back out and compares them to the artifact, so moving 3,685.5 to 3,574.6 fails the check (`PublishedProseTest`), which is the layer D-14 actually lived in |
| D-15 | `experiments/frontend-1m/README.md` (rendered from `scripts/map.py`) | the class row and the window boundary are both named "**expanded AST: nodes, slice backing, idents, spans**". #28 measured what that label is made of: node structs **26.8%**, container and allocator backing **53.1–63.4%**, attribute token streams **7.5–17.8%**, source text **1.8%**, interned names **0.5%**. The label names the majority correctly but calls half a percent of the window "idents" and omits the attributes (up to 17.8%) and the node row (26.8%) it is contrasted with, so a reader takes "slice backing, idents, spans" as the whole remainder | **closed at `e1974ed`** (PR #30, head `bb08b0a`), and closed the right way: the label is no longer typed. `map.py`'s `expand_composition` reads `experiments/ast-window/split.json`'s `window_1m.rows` and `expand_rest_class` renders the row's name from those shares, so `map.json`'s class reads "expanded AST -- the rest of the window: container and allocator backing 53.1-63.4%, source text 1.8%, interned identifier and attribute text 0.5%, attribute token streams 7.5-17.8% (1M composition, `experiments/ast-window/`)…" and the README's three tables (lines 107, 124, 162) print it. The build **refuses** a split whose own rows do not reconcile to its window and, at the 1M rung, a map whose expand rows miss that window by more than 0.1% (`test_a_split_of_another_window_fails_the_build`); `test_a_moved_ast_window_share_renames_the_residual_row` fails if a share moves in `ast-window` without moving the label. `map.py --check` → `{"ok": true, "rungs": [250000, 500000, 1000000]}` and `test_frontend_map` 10 tests OK here |
| D-16 | `experiments/typeck-window/README.md` block (rendered from `split.json` by `scripts/split.py`) | "Droppable when a function's check completes: **38.7 MB** of 659.4 MB **measured** (5.9%), at most 152.1 MB by the layout arithmetic … (23.1%)". The 5.9% share is measured at 100,000 lines; the 38.7 MB is that share multiplied by the map's 1,000,000-line window (6.92 / 118.11 × 659.4), so it is carried to 1M, while the figure beside it is correctly called arithmetic. The artifact also holds two 1M readings of `TypeckResults` that differ by 1.8× — 113.3 MB by the window ratio against 203.2 MB by the node count — and the sentence says neither | **closed at `e1974ed`** (PR #30, head `bb08b0a`). The block now reads "**38.7 MB** of the map's **659.4 MB** 1M window (5.9%), **carried** from the 100,000-line rung — where the inference and substitution share is 6.92 MB of a 118.11 MB window, measured — onto that window by the measured share, not measured there", and then prints both 1M readings of `TypeckResults`, **113.3 MB** window-scaled against **203.2 MB** node-scaled (**1.79x**), says it uses the first because every other term in the attribution is a rung share carried by the window's growth, and gives the node-scaled ceiling too: **241.9 MB (36.7%)**. The artifact carries all four fields (`typeckresults_1m_window_scaled_mb`, `_node_scaled_mb`, `_disagreement`, `droppable_arithmetic_node_scaled_mb`), and `test_typeck_window`'s 10 tests re-render the block character for character (OK here) |
| D-17 | `scripts/memory_tiers.py` (`codegen_rows_in_table` in the memory tier artifact), now fixed | the **same name** as the map's field, a third meaning: the memory probe recorded only rows whose pass is exactly `codegen_crate` (`harness/core/runner.py`'s `time_passes` probe), so its `codegen_rows_in_table` was 0 or 1 where the map's is **4** | **fixed in this change (KRI-91)** — three counts, three names, one home. `harness/core/probes.py` now carries the sets (`CODEGEN_ROWS_IN_TABLE`, `CODEGEN_BOUNDARY_ROWS`, `CODEGEN_CRATE_ROW`) and names each published count; the memory tier artifact publishes **`codegen_crate_rows_in_table`**, the probe records **`codegen_crate_rows`**, and the codegen-split self-profile block's query hits are now **`codegen_query_hits`** rather than a bare `codegen_rows`. **Artifacts whose field name changes:** the memory run's `numbers.json` (the `time_passes` probe's `by_rep` key) and `memory/gate.json` (`tiers[].series`, the `_series` block the gate and its summary read), and `codegen-split.json`'s self-profile block — all per-run, uploaded, not committed, so nothing committed is rebuilt or edited: `arms-*.json` and `experiments/mir-split/cells-*.json` keep publishing the map's five-name count as `codegen_rows`, and `map.json` and `capture-cut-500k.json` keep publishing it as `codegen_rows_in_table` — one count, two spellings, both already gated. `harness/tests/test_codegen_row_names.py` fails if the three sets collapse, if a producer's set drifts, or if a bare `codegen_rows` key comes back in the probe, and KRI-91 is closed by it |
| D-18 | `experiments/target-shape/README.md` (rendered from `results/peak.json`) | "under rustc's pre-codegen set **62.29×** \| 6,093 MB ÷ 97.8 MB (the peak converted: 93.3 MiB × 1.048576)" divides a **MiB** figure — 6,093.5, from `frontend-1m/map.json`'s `kB/1024` — by a **decimal-MB** numerator, a **1.0486×** shift, the conversion applied once (4.86% is the reciprocal reading; the deficit is 4.63%). On one basis it is **65.32×** (6,093.5 ÷ 93.291) or **65.3×** in decimal (6,389.5 ÷ 97.82) | **fixed at `7a0fec4`** (PR #39): `comparison()` derives MiB ÷ MiB (`RUSTC_PRECODEGEN_MIB`; the map's `pre_codegen_peak_mb` is kB ÷ 1024), the row prints `6,093.5 MiB ÷ 93.291 MiB`, `results/peak.json` was re-derived from its own rows with no measurement (`rows`, `fixtures` and `verdict` byte-equal to the base), and `check_render.py` now fails a printed multiple whose operands are not in one unit **or** whose value is not the quotient those operands divide to (1% band) |
| D-19 | `experiments/target-shape/README.md`, §"The constant, and what it measures" | "**The term that grows is the store and nothing else.**" The page's own rows have the non-store extra growing with the tier: `front_minus_store_mib` **3.615 → 7.302 → 13.094** (10k → 250k → 1M) as the file table goes 86 → 2,144 → 8,570 files. What the rows support is that the extra grows *slower* than the store — **3.6×** (3.615 → 13.094) against the store's **103×** (`store_reserved_mb` 0.816 → 84.092) — and shrinks as a share (**82% → 27% → 14%**), which is the next sentence's claim; the published falsifier ("a stage's peak growing faster than the store") is not triggered | **fixed at `7a0fec4`** (PR #39): the claim is now that the store grows faster and the rest falls as a share, with the term and its share — **82.29% / 26.70% / 14.04%**, rendered 82.3% / 26.7% / 14.0% — read from the `per_rung` field `front_minus_store_share_pct` in the block's closing line rather than typed, and the prose saying the 1M rung is the colab-cpu one |
| D-20 | `experiments/1m-baseline/README.md` | "— the same order as the **1.84%** spread the same instrument shows over three reps at 500k in CI". No artifact in the repository carried 1.84%, and the page named no run. The two CI runs this ledger holds give **0.63%** (`8ef61c4`) and **1.97%** (`dbbf70f`) for the 500k three-rep spread, so the clause was not contradicted — it was unsourced | **fixed in #41, withdrawn in #43** — the clause is removed, and #43 removed the replacement too: the page prints no 500k figure, and the two triples this ledger holds (0.63% `47384348386`, 1.97% `47497980635`) stay in PG-7, because the page is now rendered from that directory's logs alone |
| D-21 | `experiments/1m-baseline/README.md` | the rep-spread sentence computed its two figures against different denominators: "2.30% apart at 1M" was (8,713,836 − 8,518,232) / **8,518,232** (the smaller rep), "1.48% apart at 750k" was (6,657,652 − 6,558,884) / **6,657,652** (the larger). On one basis they are 2.30 / 1.51 over the smaller rep, or 2.24 / 1.48 over the larger | **fixed in #41, rendered in #43** — both rungs are `(max − min) ÷ min` over that tier's two `rlib` reps, the rule is printed beside the numbers, and each spread carries its operands: 2.30% at 1M (195,604 kB ÷ 8,518,232 kB) and 1.51% at 750k (98,768 kB ÷ 6,558,884 kB). `scripts/check_1m_baseline.py` re-derives both from the logs, and reads these BS-3/BS-5 rows: a row that quotes a figure the page does not print fails the gate |
| D-22 | `experiments/typeck-window/README.md`, its arms table and the split's second row | the `stub` arm is described as "the same crate with every `probe_*` body replaced by `unimplemented!()`", and `split.json` publishes its `proper` window as "the type checker on items and signatures". `scripts/gen_variant.py:stub_bodies` matches each item's **whole 26-line `_ITEM` template** — the `MarkN` struct, `impl Kernel for MarkN` and `probe_N` — and replaces it with a **3-line** `pub fn probe_N` stub, **24 lines per item** (3,192 x 24 = 76,608 = 100,000 - 23,392): the arm's crate is **23,392 lines** with no `Mark` structs and no per-item impls, and `-Zinput-stats` counts **7,309** `Item` against `base`'s **23,269**. Its own cell carries both numbers (`gen.lines: 23392`, `reps[0].input_stats.classes.Item: 7309`) | **open** — `docs/typeck-per-item.md` §1 records it and `harness/tests/test_typeck_per_item.py` asserts both counts. The split's arithmetic still closes (nested differences) and the coherence row is measured on `base`, so **42.0% is unaffected**; what moves is the *reading* of two rows: "items and signatures **12.21 MB**" is a thinner crate's proper cost, not the base crate's signature cost, and the **56.2 MB** "bodies" row contains the checker's work on 3,192 ADTs and 3,192 impls the stub arm removed. Neither figure is used as a measurement in `docs/typeck-per-item.md`, and #27's published composition is left as it stands rather than re-rendered without a replacement arm | `python3 -c "import json;c=json.load(open('experiments/typeck-window/cells/100k-stub-nt.json'));print(c['gen']['lines'],c['reps'][0]['input_stats']['classes']['Item'])"` |
| D-23 | `docs/e1-dictionary-cost.md` §5 | the `noinline` column read **6.12 MB** for `A/proc`; the artifact's `A/proc-ni/k0/noinline` is **6.18 MB** — 6.12 is that stage's `mono` arm, so the cell was shifted one column | **fixed in this change**: the report reads 6.18 MB and `experiments/generics-cost/README.md` F4 renders the artifact |
| D-24 | same page, §3 and §6 | two ratio cells were rounded up by 0.01 against `summary.json`: `A/full`/`sum`/`dyn` is **1.5449** (printed 1.55, so 1.54) and `A/proc`/`sum`/`dict` is **2.4049** (printed 2.41, so 2.40) | **fixed in this change**; `derive.py` renders the two-decimal values the artifacts give and fails on any drift |
| D-25 | same page, §2 | "the fold checksum … **1.72e18**" for kind `xor`; the binary prints **17,229,845,492,455,256,670** (`1.72e19`). The figure also had no artifact at all: `raw.jsonl` writes `0` as shape A's digest | **fixed in this change**: the exponent is corrected and the four checksums now live in `results/inspection.json`, which `reproduce.sh` writes and gates on |
| D-26 | same page, §2 | "Shared work per item is ~100 ns (`B/mix`)" — the rows give **199–222 ns** per item for `B/mix` and 64–66 ns for `B/thin` | **fixed in this change**: the report carries the measured figure, which strengthens the point it was making |
| D-27 | same page, §7 | "the clock read 3.4 GHz (= max) before and after every session" — the artifact behind it, `experiments/generics-cost/results/generics-cost.json`'s `host.freq_mhz_after`, is **630 MHz**, the `powersave` governor dropping to idle at the end of the run; the per-stage rows record no frequency | **fixed in this change**: the caveat now claims the clock at each session's start only |
| D-28 | same page, §5 | shape B's absolute peak RSS does not reproduce: the record has 9.94 and 20.52 MB, a fresh build on the same source measures **8.52–8.58 MB** for `B/mix` and **18.99–19.05 MB** for `B/thin`; shape A moves by up to **0.9%** cell by cell, not "to the page" | **marked in this change**: §5 says the shape-B rows are a recorded reading, F8 sets the fresh run beside the record, and the claim the table is used for — the arms are equal — reproduces in both runs |
| D-29 | `docs/e1-dictionary-cost.md` (until this change `reports/e1-dictionary-cost.md` in the Busting Bro captain drive) | the page the D-23…D-28 rows correct lived only in the captain drive, so this ledger could verify the corrections through `experiments/generics-cost/results/` but not through the page's own cells, and those rows stayed marked "drive-only, not re-read" | **fixed in this change**: the page is committed at `docs/e1-dictionary-cost.md`, every cell of it is rendered from `experiments/generics-cost/results/` by that directory's `report.py`, and `report.py --check --mutate` fails on a page cell edited alone or an artifact cell edited alone — both directions asserted by `harness/tests/test_generics_cost.py` |
| D-30 | `./busty selftest` on the device (`poopmachine`), at `23a4bf1b` | the run exits **2** with `{"error": "cannot read ../../../../../../tmp/tmp63h4c5rr/cells-tier-1000000.json: [Errno 2] No such file or directory"}` — a `mono-window` tier artifact looked up under a `root`-relative path that resolves into a temp directory the same run has already removed. Twice, at 2026-12-07 21:39 and 21:43 **IST** (16:09Z and 16:13Z), with `TMPDIR` on `/tmp` and on `~/.capy/work/tmpfs`; `harness/tests/test_mono_window.py` (13 tests) and `harness/tests/test_mono_per_item.py` (10) each pass when run alone, so the failure is order- or `TMPDIR`-dependent rather than in either file. The recorded line does **not** name the failing test: `test_a_missing_tier_artifact_is_an_error_not_a_skip` prints exactly it on a passing run, and `selftest`'s `detail` (the test id) was never captured | **closed in this change** (BUST-79), on the mechanism, which is real: the cells root was the module constant `EXP`, and `agree()` (per rung), `main()` (`--cells`) and four tests (their temporary copies) reassigned it to a directory with a shorter lifetime, so a build on that module after the owner removed the directory dies on the first artifact it looks for — reproduced in process (`main(["--cells", tmp])` → `rmtree` → `build()`, dying on `cells-12k.json`, which is why the recorded 1M filename is not the leak's own). The cells directory is now an argument: `build(cells)` and `tier_row(lines, cells)`, with `EXP` only ever read; `--agrees` refuses an omitted `--cells` (it would compare the record with itself; a `--cells` naming the record's own directory still exits 0), and `--cells ""` is exit 2. `test_mono_window.MonoSplitTest.test_a_cleaned_up_cells_dir_is_not_left_on_the_module` reds on the old code at the changed call (there `build(cells)` is a `TypeError`), and `CellsRootLifetimeTest` in `harness/tests/test_mono_order.py` dies `SystemExit: 2` in `load()` when `agree()`'s root is re-formed; both pass here; that file also runs both mono files in one process in both orders (24/24 at this head, 23/23 at `23a4bf1b`), requires each file to collect something, and pins the out-of-tree error naming. A green local full run at `23a4bf1b` before the change: `./busty selftest --json` → **420 ran, 0 failures, 0 errors** on the device |

## 9. Reusable reproduction commands

`results/report.md` — regenerate it from the committed CSVs:

```bash
python3 scripts/report.py && git diff --stat results/report.md results/report.html
```

At `dbbf70f` (as at `8ef61c4` and `79a57bc`) this rewrote `report.md` **byte-identically** and changed only the generated timestamp
in `report.html`, so every number in the report is the generator's reading of `results/*.csv`, not a
hand edit.

In addition, every row of the four numeric tables (63 rows: 22 hello, 18 medium, 19 cargo, 4 runtime)
and the 15-row pass table was parsed and compared cell by cell against `results/summary.csv` and
`results/phases.json` on median, min, max, CPU, max RSS and output bytes: **0 mismatches**. That
checker was a `python3 -` heredoc in the audit and is not committed (this change is docs-only); the
regeneration above is its committed-artifact equivalent.

The five claims checkers, none of which needs a build; the first four all run at `2066872`, and the
target-shape checker came with the experiment in #33 and gains the basis check in this change:

```bash
python3 scripts/check_claims.py --artifact harness/tests/fixtures/claims/real-source.json \
    --tier-artifact harness/tests/fixtures/claims/real-source.json   # flat-store block
python3 scripts/check_codegen_claims.py                            # codegen-1m block
python3 scripts/check_ratios.py                                    # store-peak + flat-store ratio pages
python3 experiments/mir-split/scripts/split.py --rung 100k=experiments/mir-split/cells-100k.json \
    --rung 250k=experiments/mir-split/cells-250k.json --rung 500k=experiments/mir-split/cells-500k.json \
    --flags experiments/mir-split/flags.json --tier-cells experiments/mir-split/cells-tier-250k.json \
    --out experiments/mir-split --check                            # mir-split block
python3 experiments/target-shape/scripts/check_render.py --mutate # target-shape block + mutations
python3 experiments/generics-cost/derive.py --check --mutate          # the experiment README's block
python3 experiments/generics-cost/report.py --check --mutate          # the published page's cells
cd experiments/generics-cost && ./reproduce.sh                         # its fingerprints and a 7-round matrix
```

`check_claims` from the CI artifact instead of the fixture:

```bash
gh run download 47497980635 -n busty-memory-dbbf70fa1e7ecc79bb39b392d6a9d48841cbf233 -D /tmp/m
python3 scripts/check_claims.py --artifact /tmp/m/memory/real/real-source.json \
    --tier-artifact /tmp/m/memory/tier/real-source.json
# or, with no network, the fixture the test suite uses:
python3 scripts/check_claims.py --artifact harness/tests/fixtures/claims/real-source.json \
    --tier-artifact harness/tests/fixtures/claims/real-source.json
```

`types-per-mloc` (the artifact holds 12 points: 4 tiers, then 8 real crates):

```bash
python3 -c "import json;d=json.load(open('/tmp/m/memory/real/real-source.json'));r=[p for p in d['points'] if p['kind']=='real'];print([round(p['store']['types']/p['lines']*1e6) for p in r])"
```

CI artifacts referenced here, all downloadable with `gh run download`:

| run | head | artifact | what it holds |
|---|---|---|---|
| 47379128054 | `e05bc5b` | `busty-memory-e05bc5bd40f3358202c1bc8bb33fce1beb949997` | master memory job before #17: tier fits 92.04 / 119.42 MB, 1M declined |
| 47379846912 | `e50f57e` | `busty-memory-e50f57eb1abd02318b9dcf861752cc8cec7d15fb` | the ladder before the 1M rung: tier fits 86.66 / 114.05 MB, no 1M point |
| 47384348386 | `4acad88` (= `8ef61c4`'s tree) | `busty-memory-bed2ee54f70a0a50269c9728df1b9ecdeea100e9` | **the artifact the current claims block re-derives from**: measured 1M tier, 86.22 / 86.61 / 113.59 / 113.98 MB, `tier_gate: measured` |
| 47497980635 | `dbbf70f` | `busty-memory-dbbf70fa1e7ecc79bb39b392d6a9d48841cbf233` | **the artifact this ledger's flat-store rows re-derive from**: measured 1M tier 87.05 / 87.45 / 114.43 / 114.82 MB, `tier_gate: measured`, gate `declined.1m` at 4,095.6 MB |

## 10. The compatibility inventory — `docs/compat-inventory.md` (BUST-72)

The page is rendered, never written: `scripts/check_compat_claims.py --write` fills its ten blocks and
expands every `{{...}}` in its prose from
`experiments/compat-inventory/results/inventory.json`, and its default mode re-renders the page and
compares it character for character, failing on any drift (`--mutate` edits every published number
one at a time and asserts the comparison catches it). The artifact is the census of
`kridaydave/blueline` at `aeb21c7b0b016d83613efe890a18004cb5346725` (`Cargo.lock` sha256
`18ca91c22acdccf077b1732daa70626bcd3c824950bfe62b070b42978bf48d4a`), produced by
`scripts/compat_inventory.py` in the `compat` job of `.github/workflows/busty.yml`: `cargo check
--locked` behind a `RUSTC_WRAPPER` that only appends argv, each unit's dep-info for the exact `.rs`
files it read, and the `syn` visitor in `experiments/compat-inventory/census` over those files. A
count here is a counter over files rustc opened — **measured** — except where a row says otherwise.

| id | what it publishes | artifact field(s) | class |
|---|---|---|---|
| CI-0 | the `provenance` block: the tree's repository, pinned commit, lockfile digest, host triple and compiler the counts came from | `provenance.blueline_rev`, `provenance.cargo_lock_sha256`, `provenance.host_triple`, `provenance.rustc`, `provenance.cargo`, `provenance.cargo_check` | measured (recorded by the run) |
| CI-1 | §1 `tree` block: crates, cargo units, `.rs` files, lines, editions, proc-macro crates, build scripts, rustc probes made by build scripts | `tree.crates`, `tree.units`, `tree.files`, `tree.lines`, `tree.editions`, `tree.proc_macro_crates`, `tree.build_scripts`, `tree.foreign_units` | measured |
| CI-2 | §2 `features` block: per-cluster crate and line counts | `features` | measured |
| CI-3 | §2 `universal` block: clusters every crate needs, and the ones no crate needs | `tree.crates`, `features` | measured |
| CI-4 | §4.1 `derives` block: derive names, their use counts, and the proc-macro crate that defines each | `maps.derives`, `proc_macro_derives`, `totals.attrs_derive_entries` | measured |
| CI-5 | §3 `tail` block: the crates with the most needs | `tail`, `tree.crates` | measured |
| CI-6 | §4.2 `buildscripts` block: `cargo:` directives printed, tools driven, processes run | `tree.build_scripts`, `build_scripts_detail.directives`, `build_scripts_detail.tools`, `build_scripts_detail.commands`, `build_scripts_detail.crates` | measured |
| CI-7 | §4.5 `order` block: the greedy order of attack and the crates each step makes compilable | `order`, `tree.crates`, `tree.lines` | the counts are measured; **the order is arithmetic** — greedy set cover over those counts, with a crate compilable only when its own needs and all its dependencies' are met |
| CI-8a | §4.4 `editions` block: crates per edition | `tree.editions` | measured |
| CI-8 | §4.3 `bounds` block: the most-used trait bounds | `maps.bounds_by_name`, `totals.bounds` | measured |
| CI-9 | §4.4 `cfgpreds` block: the most-used cfg predicates | `maps.cfg_names`, `totals.attrs_cfg`, `totals.attrs_cfg_attr` | measured |
| CI-10 | §5 `absent` block: for each cluster, the crates that do **not** need it — the measured zeros | `absent`, `tree.crates` | measured |

Reproduce it:

```bash
python3 scripts/compat_inventory.py --out /tmp/compat
python3 scripts/compat_inventory.py --compare /tmp/compat/inventory.json
python3 scripts/check_compat_claims.py --mutate
```
## 11. docs/busty-compiler-architecture.md and experiments/syn-cost

The architecture page states the per-phase budget the compiler is written against. Every figure
in its block is rendered from a committed artifact by `scripts/check_compiler_budget.py`, which
fails on a character of drift and on any prose figure the block does not hold; its own tests are
`scripts/test_check_compiler_budget.py`, and both run in the `selftest` job.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| AB-1 | the design's peak is **159.518 MiB = 167.27 MB at 1,000,000 lines**, the codegen stage (was 171.682 / 180.02 before §12) | `experiments/pipeline/results/pipeline.json` (`1m` `join-fresh` peak 133.133 MiB) **+** four add-ons the prototype does not hold: the module tree 2.0 MiB (judgement), the impl index 3.172 MiB (AB-3), a decoded dependency image 14.305 MiB (judgement, `METADATA_ALLOWANCE_MB`) and the instance set 6.907 MiB (AB-4) | **derived** (one measured composed arm plus one measured per-item rate and three judged rows) | `./scripts/check_compiler_budget.py --mutate --json` |
| AB-2 | the flat store's reserved arenas are **67.756 MiB / 71.05 MB** (were 80.197 / 84.09 before §12) | `harness/tests/fixtures/claims/real-source.json` (1m point: files 68,560 + body 9,129,628 + HIR scaled 39,136,620 + types 3,408,180 + preds 216 + def index 13,995,248 + strings 5,308,416) and `pipeline.json`'s `store_reserved_bytes`, which agree | **measured**, both artifacts | same |
| AB-3 | the coherence index is **3.172 MiB** (104 B per impl over 31,986 impls) | impl count from the 1m point above; the 104 B is layout arithmetic (`docs/typeck-per-item.md`, R1-R3) | **derived**, and **judgement** on the per-impl bytes | same |
| AB-4 | the per-item index the codegen feed needs is **6.907 MiB**, 40.0 B per item over 181,069 items, and the monomorphisation instance set is priced at the same rate as **judgement** (±2x) | `experiments/target-shape/results/peak.json` `index_held_bytes` ÷ `items` — **the prototype's bundle index, which maps an item to its bytes on disk, not an instance set** | **measured** rate for the feed index; **judgement, carried** for the instance set | same |
| AB-5 | one item's IR (fresh context) adds **32.012 MiB** to the front half, and one module costs **24.629 MiB** over an empty context (was 32.000 before §12) | `pipeline.json` (133.133 − 101.121) and `experiments/codegen-feed/results/feed.json` (`floor1` 52.625 − `floor0` 27.996) | **measured** (the second is at the 100k rung and is labelled so) | same |
| AB-6 | the 150 MB internal target is **missed by 11.5%** (3.3% **under** with both levers applied — no instance set, no decoded image after resolve), and the 10x bar is **met with 5.22x of headroom** (5.00x with the instance set at its ±2x ceiling); was missed by 20.0% / 5.2% over / 4.85x / 4.66x before §12 | arithmetic on AB-1 against 150 MB (decimal) and against 831.9 MiB (PG-2) | **derived** | same |
| AB-7 | the parse phase holds **one file**: 6.553 MiB measured over `regex-automata-0.4.19` (its whole-crate stream peak, 100 files), and the worst single file on the 500k tier adds 0.383 MiB above the run's high-water mark | `experiments/syn-cost/results/syn-cost.json` (`max_file_growth_bytes`, which is an incremental growth and a lower bound; `max_file_live_bytes` is a post-drop residual and is not quoted) | **measured** | `./experiments/syn-cost/scripts/check_render.py --mutate` |
| AB-8 | the stages are **ingest 117.426 / type check 120.795 / codegen 159.518 MiB**, each built as a sum of the rows resident in it (was 129.602 / 132.971 / 171.682 before §12) | the rows above, plus the fresh-context arm's own ingested peak (`pipeline.json` 101.121) as the base *one* arm throughout | **derived** | `./scripts/check_compiler_budget.py --text` |
| SC-1 | holding a parsed crate costs **1,413.8 B per source line** (12.1 kB per top-level item); 1,413.84 MB at 1M lines | `experiments/syn-cost/results/syn-cost.json` rows `hold` at 100k/500k (per-line readings 0.13% apart) | **measured** at two rungs; the 1M cell is **extrapolated** through the origin | `./experiments/syn-cost/scripts/measure.py --tiers 100k,500k` |
| SC-2 | one file at a time costs the file and not the crate: streaming peak 0.567 MiB at 100k and 1.025 MiB at 500k of live allocation | same artifact, `stream` rows | **measured** | same |
| SC-3 | the front end's own structures: `syn::Item` 352 B, `syn::Expr` 176 B, `syn::Stmt` 352 B, `syn::Type` 224 B, `proc_macro2::TokenTree` 32 B | same artifact, `sizes` rows (`size_of` on syn 2.0.119) | **measured** | `./experiments/syn-cost/target/release/syn-cost sizes` |

## 12. The packed HIR node, and every published row it moved (`capy/shrink-the-store`)

The store's largest row was a 16-byte node: `kind: u8`, three bytes of alignment padding, a
`Span` (8), a `DefId` (4). The kind now rides in the definition word's low three bits, so the
node is 12 B and the padding is gone. Nothing else in the store changed: the store digest is
byte-identical to the committed one at all three rungs (`8a7b9b98…` at 1m), and every row below
`hir` is the same bytes as before, row for row.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| C2-1 | the store's seven rows at 1m, folded: **0.07 / 9.13 / 39.14 / 3.41 / 0.00 / 14.00 / 5.31 = 71.06 MB** reserved (67.17 held), where the same rows read **0.07 / 9.13 / 52.18 / 3.41 / 0.00 / 14.00 / 5.31 = 84.10** at 16 B a node | `experiments/pipeline/results/pipeline.json` → `summary.per_rung[tier=1m].arms.join.store_rows`, and `harness/tests/fixtures/claims/real-source.json` → `points[label=1m].reserved_by_row` | measured at 1,000,000 lines (3,261,385 HIR nodes) | `python3 -c "import json;d=json.load(open('experiments/pipeline/results/pipeline.json'));r=[x for x in d['summary']['per_rung'] if x['lines']==1000000][0]['arms']['join'];[print(k,v['reserved']/1e6) for k,v in r['store_rows'].items()]"` |
| C2-2 | the HIR row is **39.14 MB over 3,261,385 nodes at 12 B**, of which **26.09** is the span and **13.05** the packed kind/definition word; the same nodes at 16 B were **52.18 MB**, so the pack is **13.05 MB** | same artifact: `store_arenas.hir.entries`, `store_hir_node_bytes`, `store_rows.hir` | measured | same command, `store_arenas['hir']` |
| C2-3 | path-row reserved **91,574,620 B**, HIR **59,664,372 B** (4,972,031 x 12), was 111,462,744 / 79,552,496 | `experiments/store-peak/peak.json` `fingerprint`; `experiments/frontend-1m/store-1m.json` `point` | measured | `python3 -c "import json;print(json.load(open('experiments/store-peak/peak.json'))['fingerprint'])"` |
| C2-4 | the tier fit's four rows: **74.01 / 74.40 / 94.54 / 94.93 MB** (was 87.05 / 87.45 / 114.43 / 114.82) | `harness/tests/fixtures/claims/real-source.json` `verdict.fits.tier` | measured at 1,000,000 lines, `tier_gate: measured` | `python3 -c "import json;d=json.load(open('harness/tests/fixtures/claims/real-source.json'));[print(s['total_mb']) for s in d['verdict']['fits']['tier']['scaled']]"` |
| C2-5 | the real-crate fit's four rows: **37.15 / 37.54 / 45.14 / 45.54 MB** (was 44.25 / 44.64 / 54.91 / 55.30) | same artifact, `verdict.fits.real` | extrapolated 15.1x from `regex-automata-0.4.19` (66,034 lines), backtest **+21.05%** | same command, `fits['real']` |
| C2-6 | the store's own process at 1m: **201.8 MiB path-row / 156.0 MiB folded** (was 220.8 / 168.6); arenas **91.58 / 71.05 MB**, ratio **92.7-94.8x** and **118.6-121.3x** (were 76.5-78.3x and 100.7-103.0x) | `experiments/store-peak/peak.json` `summary.ratios.rows` | measured, two reps | `python3 ./scripts/store_peak.py verify --artifact experiments/store-peak/peak.json --tiers 250k,500k,1m --reps 1` |
| C2-7 | the composed pipeline at 1m: **159.234 MiB reused / 133.133 MiB fresh** (was 171.391 / 145.297) = **166.97 / 139.60 MB**, i.e. **16.97 MB over and 10.40 MB under** the 150 MB target (was 29.72 and 2.35 over); ingest+lower **101.145 MiB = 106.06 MB** (was 113.230 / 118.73) | `experiments/pipeline/results/pipeline.json` `summary.per_rung[tier=1m]` | measured, one arm per rung, equivalence green | `python3 experiments/pipeline/scripts/check_render.py --artifact experiments/pipeline/results/pipeline.json` |
| C2-8 | the slopes: store **0.3742** MiB/1,000 items (was 0.4429), join **0.5792** (0.6477), fresh **0.4325** (0.4998), batch **0.9813** (1.0479), module-batch **6.3985** (5.0723); the join's residual over store+feed alone **-0.0042 / +0.0253** (was -0.0044 / +0.0239) | same artifact, `summary.slopes` | measured, least squares over three rungs, residual beside it | same command |
| C2-9 | `docs/typeck-per-item.md`'s headroom arithmetic: store **71.06**, ingest+lower **106.06**, left of 150 **43.94**, composed **166.97 / 139.60** | the two artifacts above, re-derived by `harness/tests/test_typeck_per_item.py:check_figures` | measured, re-derived | `python3 -m unittest harness.tests.test_typeck_per_item` |
| C2-10 | `experiments/frontend-1m`: store totals **91.57 / 79.76 / 71.05 MB** (was 111.46 / 99.65 / 84.09), HIR row **59.66 MB / 18.3 B per counted node** (was 79.55 / 24.4), rustc-over-store **6.0x** (was 4.5x) | `experiments/frontend-1m/store-1m.json` `point`, rendered into `map.json` and the README by `experiments/frontend-1m/scripts/map.py` | measured | `python3 -m unittest harness.tests.test_frontend_map` |

**What still carries the pre-pack store, and why — this PR (#60, `capy/shrink-the-store`).**
`experiments/target-shape/results/peak.json` was measured with its 1m rung on the free Colab CPU
runtime, which this crew cannot re-reach from this host, so it is the one page that still prices the
16-byte store. Its numbers, and what the same host would read after this change (arithmetic on two
measured rows, **not a measurement**, and no page publishes it as one):

| `target-shape/results/peak.json` field | as committed (16-B store) | after C2 (12-B store) |
|---|---:|---:|
| `store_reserved_mb` at 1m | 84.092 MB | **71.047 MB** |
| `max_over_stages_mib` (composed, front half + read pass) | 93.291 MiB | **80.850 MiB** |
| `batch_peak_mib` | 177.228 MiB | **164.787 MiB** |
| `holding_cost_mib` (batch minus composed) | 83.937 MiB | 83.937 MiB — the store is in both arms |
| `stages_mib['read']` | 2.4 MiB | 2.4 MiB — the read pass holds one block, not the store |

The pipeline page's carried row (`front half, read pass a stand-in, MiB 93.291`) is that same
artifact's reading, so the two pages agree with each other and differ from the live store by exactly
the 12.44 MiB (13.05 MB) the pack removed. Everything else that printed the store's rows has been
re-rendered from its own generator: flat-store README, store-peak README and `peak.json`, pipeline
README and `results/pipeline.json`, frontend-1m, mono-window's `split.json`,
`docs/typeck-per-item.md`, and the root README's budget bullet.

## 13. The compiler's first slice — `compiler/slice/hello` (#59, `0dbf3689`; re-measured at `bust-91-sync` 4d27e043)

`docs/busty-compiler-architecture.md` is the design; this is the first commit that runs a program. The
README's block ("The first slice: `fn main() { println!("hello"); }`, through `RUSTC=`") is rendered from
`compiler/slice/phase-stamps.json` by `scripts/compiler_slice.py` and gated three ways: `--check`
re-renders the block from the artifact and fails on one character of drift, `--mutate` requires every
number in it to be caught by that comparison, and `harness/tests/test_compiler_slice.py` runs in
`./busty selftest`. The `selftest` job also builds the same fixture on the runner and uploads what it
stamps (`compiler_slice.py --measure --out slice-stamps.json`, kept 90 days); it is not compared to this
host's artifact, because two hosts do not share one process floor.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| HS-1 | the phase table, **11 rows × 5 columns** (parse → link): `VmHWM`/`VmRSS` 8724 kB at `parse`, 10208 kB at `codegen` and `link`; `defs`/`hir`/`bodies` 0/0/0 for the first two rows, then 1/2/1 at `lower` and on — **the program's own rows**, because the two spliced preludes are set aside and reported once as `prelude_rows` (172 defs / 240 hir / 84 bodies at this head), and the block says so | `compiler/slice/phase-stamps.json` at this head, `stamps[]`; `--check --mutate` re-derives every cell of the table and of the paragraph under it | measured — every cell re-read here | `python3 scripts/compiler_slice.py --check --mutate` (prints `peaks.hello 10208`, 129 mutations caught) |
| HS-2 | "Peak over the run: **10208 kB**" | same artifact, `max(stamps[].vm_hwm_kb)` = 10208 at two rows | measured | `python3 -c "import json;d=json.load(open('compiler/slice/phase-stamps.json'));print(max(s['vm_hwm_kb'] for s in d['stamps']))"` |
| HS-3 | "**11** phases stamped once each, in the driver's order" | same artifact: 11 `stamps[]`, phase names unique, order = `pipeline.rs`'s phase list | measured | `python3 -c "import json;d=json.load(open('compiler/slice/phase-stamps.json'));print(len(d['stamps']),[s['phase'] for s in d['stamps']])"` |
| HS-4 | "the module was assembled by **`llc 23.1.3`** and the object linked by **`cc`**" | same artifact, `compiler.llc` `llc 23.1.3`, `compiler.cc_version` `cc (GCC) 16.2.1 20260810` | measured | same artifact, `compiler` block |
| HS-5 | "The subject is `compiler/slice/hello/src/main.rs` at sha256 **`0955a8767e80cb2d`**" | same artifact, `subject.sha256`; the file re-hashed here reads `0955a8767e80cb2d29f2ce12ed50ac1ebf37612fc8d93ffd734029da7ba23be1` | measured | `sha256sum compiler/slice/hello/src/main.rs` |
| HS-6 | "compiles this crate, and the executable cargo hard-links prints `hello` and exits 0" | same artifact, `program.stdout` `"hello\n"`, `program.exit` 0; `tests/rustc_contract.rs` asserts the drop-in contract in CI | measured | same artifact, `program` block; `cd compiler/slice/hello && RUSTC=<bustc> cargo build` |
| HS-7 | the scope: "a debug build … these are process-floor readings, **not a budget claim**", "`VmHWM` is a peak the kernel may lower under reclaim", "Measured on the device `poopmachine`, not in CI" | same artifact, `notes` (verbatim source of the caveat), `host` `poopmachine`, `measured_at` `2026-12-08T09:25:58Z`, `build_s` 0.179 | measured (labels read from the artifact) | same artifact, `notes`/`host`/`measured_at` |

Two readers' notes the rows carry: the series is **not monotone by construction** — the driver's comment
and the artifact's `notes` both say the kernel may lower `VmHWM` under reclaim, which is why the block
prints the run's maximum beside the per-phase readings; and at one line every row is the debug build's
process floor, so none of it is a number the 150 MB budget is argued from. The budget rows that are
live are in §11 (the design's per-phase allotment) and §12 (the 12-byte store).

## 14. The backend swap — `experiments/forge` (BUST-78, issue #64)

Forge (`0xtlt/forge`, pinned release v0.1.6, plugin sha256 `4d55384f…`) replaces rustc's codegen
backend and keeps rustc's front end. Both arms run **rustc 1.99.1**: the reference is `rustc`, the
forge arm is the same binary exec'd by `experiments/forge/scripts/forge_rustc.sh` with
`-Zcodegen-backend=<plugin>`. Peaks come from the denominator instrument unchanged; the codegen split
from `-Zno-codegen` (medians of three reps) and `-Ztime-passes`. Artifacts:
`experiments/forge/results/forge.json`, `experiments/forge/results/forge-prior.json` (the artifact the
last run measured on top of, saved by the merge before it writes, and the repeat table's second
operand), `experiments/forge/results/phases.json`, `experiments/forge/results/hello.json`. Every row
below is
rendered from them by `scripts/forge_measure.py`, which `harness/tests/test_forge.py` runs inside
`./busty selftest`, so a cell here cannot drift from the page it mirrors.

<!-- forge:ledger (rendered from experiments/forge/results/*.json by scripts/forge_measure.py; re-derived by check) -->
| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| FG-1 | "both arms ran rustc **1.99.1** (58cf8f9c3), the forge arm exec'd by the wrapper sha256 `2ef704700030…` with backend sha256 `4d55384fa114…`" | `results/forge.json`, `rungs[*].arms[*].arm_identity` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-2 | "1M: rustc **7,895.0 MiB**, forge **7,903.4 MiB** (tree PSS)" | `results/forge.json`, `rungs[host=ci, id=tier-1m]` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-3 | "1M: forge − rustc **+8.4 MiB (+0.1%)**" | same row, both operands printed | measured (arithmetic) | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-4 | "1M: build CPU **81.93 s** against **58.51 s**, **1.40× less**" (the host is unpaired for at least one arm; an observation, not a claim) | `results/forge.json`, `rungs[host=ci, id=tier-1m].arms[*].cpu_s` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-5 | "1M: the rlib is **94.1%** of rustc's (721,655,270 B against 766,503,644 B)" | same row, `bytes.total` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-6 | "250k: rustc **2,152.8 MiB**, forge **2,139.5 MiB** (tree PSS)" | `results/forge.json`, `rungs[host=ci, id=tier-250k]` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-7 | "250k: forge − rustc **-13.3 MiB (-0.6%)**" | same row, both operands printed | measured (arithmetic) | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-8 | "250k: build CPU **18.04 s** against **12.97 s**, **1.39× less**" (the host is unpaired for at least one arm; an observation, not a claim) | `results/forge.json`, `rungs[host=ci, id=tier-250k].arms[*].cpu_s` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-9 | "250k: the rlib is **94.1%** of rustc's (179,883,448 B against 191,087,928 B)" | same row, `bytes.total` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-10 | "1M: the front half is **6,135.9 MiB** (rustc) and **6,132.0 MiB** (forge), `-Zno-codegen`, medians of 3 reps — **-0.1%**" | `results/phases.json`, `runs[host=ci, tier=1m]` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-11 | "1M: `codegen_crate` adds **2,344.3 MiB** (rustc) and **2,150.4 MiB** (forge), instrumented — **-8.3%**" | same row, `codegen.rss_start_kb`/`rss_end_kb` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-12 | "1M: resident at `codegen_crate` start is **5,827.1 MiB** (rustc) and **5,804.1 MiB** (forge)" | same row | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-13 | "250k: the front half is **1,695.0 MiB** (rustc) and **1,693.7 MiB** (forge), `-Zno-codegen`, medians of 3 reps — **-0.1%**" | `results/phases.json`, `runs[host=ci, tier=250k]` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-14 | "250k: `codegen_crate` adds **569.8 MiB** (rustc) and **518.4 MiB** (forge), instrumented — **-9.0%**" | same row, `codegen.rss_start_kb`/`rss_end_kb` | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-15 | "250k: resident at `codegen_crate` start is **1,640.0 MiB** (rustc) and **1,642.1 MiB** (forge)" | same row | measured | `python3 experiments/forge/scripts/forge_measure.py check` |
| FG-16 | "forge's 89 MB against LLVM's 232 MB is the size of the `rustc` binary it produced, not process memory" | upstream: their benchmarks page | unverified (not a memory figure, and not measured here) | — |
<!-- /forge:ledger -->

**What the page's conclusion rests on.** Two readings of each arm: the reference arm moved by more between
runs of the same runner than the forge arm repeated to, so a between-arm difference smaller than that
spread is not claimed — which is every rung from 250k up. Those spreads are printed on the page's
repeat table rather than restated here, because a figure this section typed is a figure no row holds.
The stable facts are the shape of the peak (the front half reads the same on both arms) and the CPU
and byte columns, which are not peaks.

## Counts

| Section | measured | extrapolated | unverified | withdrawn |
|---|---:|---:|---:|---:|
| results/report.md (39 rows: the 27 former README rows — one number corrected in #20, D-6 — plus 12 report rows covering 100 table rows) | 39 | 0 | 0 | 0 |
| flat-store README (22 rows) | 16 | 4 (FS-6b, FS-12, FS-13, FS-14) | 2 (FS-16, FS-17) | 0 |
| flat-bundle README (8 rows) | 5 | 3 (FB-3, FB-4, FB-7) | 0 | 0 |
| equiv README (6 rows) | 5 | 0 | 1 (EQ-4b) | 0 |
| 1M experiments (§6, 26 rows) | 26 | 0 | 0 | 0 |
| AST window (§6, 12 rows) | 8 (AW-1, 2, 3, 7, 9, 10, 11, 12) | 4 (AW-4, 5, 6, 8) | 0 | 0 |
| typeck window (§6, 13 rows) | 11 (TW-1…9, 11, 13) | 2 (TW-10, 12) | 0 | 0 |
| composed shape (§6, 15 rows) | 14 (TS-1…10, 12…15) | 1 (TS-11) | 0 | 0 |
| mono window (§6, 16 rows) | 14 (MW-1…10, 12, 13, 14, 16) | 0 | 2 (MW-11, 15) | 0 |
| compiler architecture (§11, 8 rows) | 4 (AB-2, 4, 5, 7) | 4 (AB-1, 3, 6, 8 — derived, with AB-3's per-impl bytes judgement) | 0 | 0 |
| syn-cost (§11, 3 rows) | 3 (SC-1…3) | 0 | 0 | 0 |
| runtime dialect cost (§6, 12 rows) | 11 (GC-1…11) | 0 | 1 (GC-12) | 0 |
| per-item typechecking note (§6, 10 rows) | 6 (PI-1, 2, 3, 4, 8, 9) | 4 (PI-5, 6, 7, 10) | 0 | 0 |
| compatibility inventory (§10, 12 rows) | 11 (CI-0…6, 8, 8a, 9, 10) | 1 (CI-7, the order of attack) | 0 | 0 |
| codegen feed (§6, 6 rows) | 5 (CF-1, 3, 4, 5, 6) | 1 (CF-2) | 0 | 0 |
| blanket case (§6, 6 rows) | 5 (TB-1, 2, 3, 5, 6) | 1 (TB-4, judgement, layout) | 0 | 0 |
| 1M baseline (§6, 7 rows) | 6 (BS-1, 2, 3, 5, 6, 7) | 0 | 0 | 1 (BS-4) |
| programme numbers (11 rows) | 8 (PG-1, 3, 6, 6a, 6b, 7, 8, 9) | 1 (PG-2) | 0 | 2 (PG-4, PG-5) |
| the packed HIR node (§12, 10 rows) | 9 (C2-1…4, 6, 7, 8, 9, 10) | 1 (C2-5) | 0 | 0 |
| denominator (§6, 11 rows) | 11 (DN-1…11) | 0 | 0 | 0 |
| the compiler's first slice (§13, 7 rows) | 7 (HS-1…7) | 0 | 0 | 0 |
| the backend swap (§14, 16 rows) | 15 (FG-1…FG-15) | 0 | 1 (FG-16) | 0 |
| **total (276 rows)** | **239** | **27** | **7** | **3** |

**What the §6 audit established.** The two front-end windows and the composed shape were audited against their own artifacts, and
their own checkers settle the point: `ast-window/scripts/split.py --check` re-derives `split.json` and
the README block from the three arms plus the 100k repeat (0 problems), and
`harness/tests/test_typeck_window.py` re-derives the typeck split from the committed cells and
re-renders its block character for character (10 tests OK).

The AST window's numbers hold as worded: 1,424.2 MB at 1M, node structs 381.1 MB (26.8%), spans
58.1 MB, attributes 107.5–253.2 MB, source 25.8 MB, names 7.2 MB (0.5%), and backing 756.9–902.6 MB
(53.1–63.4%) as the difference. Three things a reader should carry: the window total is the
**unprofiled** arm of `arms-1000000.json` (the profiled one reads 1,425.3 MB at a 10,394.1 MB peak);
the attribute range's top end is a **one-run** 250k Colab cell; and the name row has a second,
independent estimate 5% higher (7.53 MB) that the block does not print.

The typeck window's numbers hold as worded too, with its two negatives stated: the per-node cost is
**not resolvable** (−3.6 MB over 344,736 added nodes against a 6.2 MB rep spread), and the 73 B/node
figure is **layout arithmetic** that this crate does not reproduce — 20.3 MB at 291,906 nodes, 203.2 MB
at the 1M node count — so the droppable share is **38.7 MB** — a share measured at 100k and carried to the map's 1M window —
and **152.1 MB at most by arithmetic**, and it is the second that should be quoted as the bound.

**Both defects from the last pass are closed at `e1974ed` (PR #30).** D-15: frontend-1m's residual row
is now **rendered** from `experiments/ast-window/split.json`'s `window_1m.rows` by `map.py`
(`expand_composition` / `expand_rest_class`), so `map.json` and the README's three tables read
"container and allocator backing 53.1-63.4%, source text 1.8%, interned identifier and attribute text
0.5%, attribute token streams 7.5-17.8%"; the build refuses a non-reconciling split (and, at 1M, a map
more than 0.1% off the window), and three tests pin it. D-16: the typeck block now says **carried from
the 100,000-line rung**, prints both 1M `TypeckResults` readings — 113.3 MB window-scaled against
203.2 MB node-scaled, **1.79x** — says which it uses and why, and gives the other's ceiling,
**241.9 MB (36.7%)**. Verified here from the artifacts, not from the change's description:
`map.py --check` → `{"ok": true, "rungs": [250000, 500000, 1000000]}`, `test_frontend_map` 10 tests OK,
`test_typeck_window` 10 tests OK, and `ast-window/scripts/split.py --check` still 0 problems.

**The composed shape (#33) is the strongest-instrumented page in §6 and the weakest-scoped, and both are
stated.** `check_render.py --mutate` re-renders its block character for character, refuses any number
outside the block that is not inside it, and caught **106 of 106** flipped tokens. Its three equivalence
checks are in the artifact as digests, not as prose: `stream == audited` store sha at every tier
(`8a7b9b98…` at 1M), one bundle sha per tier for both modes (`a188d733…`), and `mismatches: 0` over
181,069 items / 3,261,385 HIR rows / 104,526 bodies. It is a prototype with no type checking, no
codegen and no CI job, and it says so three times. Two rows needed care and are now fixed at `7a0fec4`: **the page's 62.29× under rustc's
pre-codegen set was mixed-basis**, 4.63% low (a 1.0486× shift) against the one-basis **65.32× =
6,093.5 MiB ÷ 93.291 MiB** (D-18), and "the term that grows is the store and nothing else" was
one notch stronger than its own rows, which have the non-store extra growing 3.6 → 13.1 MiB while
shrinking as a share — 82.29% → 26.70% → 14.04%, now rendered per rung (D-19).

**One reading of the store-peak page is corrected, and no number of it moves.** TS-10 reproduces the
store's own process at **167.6 MiB** in its own session (the published figure is 168.6 from another) and
finds the gap to the arenas is mostly the ingest's **row-for-row audit** — the fidelity gate's own copy of
the crate's shape, 74.3 MiB at 1M — which the streaming entry point drops. So a streaming front half does
not beat the store it contains: it is the same store with the instrumentation attached to a run. SP-1…SP-6
stand as measured.

**D-13 and D-14 are closed at `da0411c` (#34), and each closure was re-derived here rather than read
off the change's description.** D-13: `capture-cut-500k.json` no longer calls two patterns one name —
`codegen_rows_in_table` is the map's five-name set under the name `map.json` uses (4), and
`codegen_boundary_rows` is the two rows a codegen window is read from (2), with both `patterns` lists in
the artifact. I downloaded the run's own table (CI 47497980635, `stderr_full_rep1.txt`, 20,334,402 B,
`sha256 8089fd1c…`), re-ran `capture_cut.py` on it, and its output is **equal to the committed
artifact**: whole 228,548 rows / 4 / 2, capture 44,947 / 0 / 0; the script exits 2 on a table that parses
to no rows. D-14: the codegen block's column reads "CGU-split share of the 1-worker increment" and every
cell prints its operands (`1955.8 MB of 3685.5 MB (53.1%)`), the prose names 3,685.5 MB as the share's
denominator and 3,574.6 MB as the four-worker arm's, and the mixed-arm 54.7% is gone — and it cannot come
back silently, because `check_codegen_claims.py`'s `prose_problems` reads both denominators back out of
the sentence and fails if the wording moves. The same pairing was wrong at the other rungs, which
re-checks from the evidence (500k: 1,055.7 ÷ 1,899.5 = 55.6%, not of the 1,881.0 MB column; 250k:
594.5 ÷ 1,023.0 = 58.1%, not of 801.8 MB). Gates at this head: `check_codegen_claims.py` → `ok`,
`check_claims` / `check_ratios` → `ok`, `test_codegen_split` 32 tests OK, `test_frontend_map` 14 tests OK,
`./busty selftest` **312 ran / 0 failures**.

**D-17 is closed at `543ede4` (#36, KRI-91), and the three counts now have three names.** `harness/core/probes.py`
carries the sets — `CODEGEN_CRATE_ROW` (`codegen_crate`), `CODEGEN_BOUNDARY_ROWS` (the two rows a codegen
window is read from) and `CODEGEN_ROWS_IN_TABLE` (the map's five) — so a published count names which set
it counts. The memory tier artifact publishes **`codegen_crate_rows_in_table`** measured from
`harness/core/runner.py`'s `codegen_crate_rows` (`scripts/memory_tiers.py:178`), one name for one pattern
set, where it used to write `codegen_rows_in_table` with a third meaning. `test_codegen_row_names`
pins that the three stay distinct and that a table carrying all of them reads three different counts
(4 tests OK here). Verified from the source, not from the change's description: `memory_tiers.py` writes
`codegen_crate_rows_in_table` and reads it back at both of its consumers (lines 364, 581), and no
`codegen_rows_in_table` write remains in the memory family.

**What this pass added, and what it verified.** Six merges landed between `19964bb` and `146d2871`, and the
rows for them are above. Verified here rather than taken from the PR text:

- **#43** — `scripts/check_1m_baseline.py --mutate --json` reads `{"ok": true, "mutations": {"caught": 283, "missed": []}}`; the gate is a step **inside the required `selftest` job** (`.github/workflows/busty.yml`, the `selftest` job's "Gate the 1M baseline page against its own logs" step); and a mutation of my own — 8,318.6 → 8,381.6 in the 1M `rlib` row — makes it exit **2** with the diff. That is what closes D-20 and D-21: the page is now rendered from the logs, both spreads are `(max − min) ÷ min` (2.30% at 1M, 1.51% at 750k), and the unsourced 1.84% is gone (BS-4, withdrawn).
- **#44** — `experiments/codegen-feed` is the section's only two-rung codegen measurement: 250k feed **62.2 MiB** against batch **325.8** (**5.24×**), two slopes that are **fits** on two points (CF-2), and a page that says **no 1M number is claimed** in three places (CF-5). Its `check_render.py --mutate` catches **56** block and **8** prose mutations, none missed.
- **#45** — `scripts/check_citations.py` resolves **23 of 23** citations, and an empty scan **exits 2** ("no citation was read at all, so nothing was checked"), so the gate cannot pass vacuously. **PG-9**'s `K` re-derives from its own operands as recorded: 245.362 / 41.138 = 5.964 = 1 + `K` → **`K` = 4.964**, `n*` = 4 × 5.964 = **23.86**, the marginal −8.409 MB inside the run's 59.703 MB rep spread. The CI artifact behind it (21 MB) was not re-downloaded in this pass; its numbers are quoted from the row's own operands.
- **#46** — **D-22 is verified from the cells, not from its description**: `100k-stub-nt.json` carries `gen.lines` **23,392** and `input_stats.classes.Item` **7,309** against `base`'s **23,269**, with `gen.counts.bodies` 3,192 — so the stub arm's "items and signatures" row is a **thinner crate's** proper cost, exactly as the row says, and the coherence row (42.0%) is unaffected because it is measured on `base`.
- **#47** — the residue is **10.1 MiB (2.2% of the window, ±2×)** and the four net-RSS rows re-read from `cells-body.json`: `window_kb` 55,418 / 62,136 / 48,480 / 41,155 = **54.12 / 60.68 / 47.34 / 40.19 MB** with the 8,072 kB spread the page quotes, and the MIR-off inversion (64.54 against 40.19 MB) is in the same artifact.
- **#48** — `experiments/generics-cost/derive.py --check --mutate` reads `{"ok": true, "mutate": true, "figures_bytes": 7245}`, and GC-1's four `dyn`/`dict` medians re-read from `results/summary.json` (1.5449 / 1.4779 / 1.5039 / 1.4024). The corrections D-23…D-28 targeted `reports/e1-dictionary-cost.md` in the **Busting Bro** captain drive, which this thread could not read; that page is now committed as `docs/e1-dictionary-cost.md` and gated (#50, `f1c1495f`), so the rows point there and the "not re-read" marking is gone (D-29 records the gap and its closure).

**The budget sentence BUST-2 stood behind is not a 1M budget, and it is now replaced by a measured one.** 150 − 84.10 − 65.24 = 0.66 MB mixed **rungs** (a 1M store term and a 1M target against a **250k** feed) and **bases** (decimal-MB arena bytes against a MiB process peak). The 1M line is now a reading: `experiments/pipeline` composes both halves in one process and reads **179.72 MB** with one reused LLVM context and **152.35 MB** with a fresh context per item at 1M, against **118.73 MB** of ingest+lower (PI-8), so the 150 MB target does not close and the store is the term that decides it (PI-10). The 250k feed's **65.24 MB** is not a 1M term and is no longer subtracted as one.

**What this pass added.** #50 put the dialect-cost page in the repo and gated it, and #51 priced the one
case `docs/typeck-per-item.md` could not. Verified here:

- **#50** — `experiments/generics-cost/report.py --check --mutate` reads `{"ok": true, "mutate": true, "page_bytes": 15342}`: every cell of `docs/e1-dictionary-cost.md` is rendered from `experiments/generics-cost/results/`, and a cell edited alone (page side or artifact side) fails. `harness/tests/test_generics_cost.py` is **9 tests**, and it runs inside `./busty selftest`, so the page cannot drift between CI runs. **D-29 is that provenance gap, and it is closed**: D-23…D-28 now point at the committed page, and the "drive-only, not re-read" marking is gone from those rows and from this summary.
- **#51** — `experiments/typeck-blanket`'s ladder re-read from `artifact.json`: the blanket impl adds **+6.51 to +14.51 MiB** to `coherence_checking`'s window over **4,336 → 43,312** pairs (**9.99×**) while the term's own span is **0.60×**, the 1M rung is **excluded** because its pair term reverses sign (**−214.76 MiB**), and the index rows are layout judgement (**1.15 / 0.26 MB**, ±2×). `test_typeck_blanket` **11 tests OK**. **The coherence floor does not move**: the pair term is transient, flat in pair count, and not retained state.
- **GC-12 stands as unverified, and the committed page now says so itself**: §7 records that the early 1.5× session at load 1.85 kept no log and is "a warning about the host, not a measurement". That is the disclosure the row wanted; what would close it is a session log, not a re-render.

**One arithmetic row labelled, not edited:** the plan's floor "~122 MB one codegen unit's IR" is
1,955.8 ÷ 16 (CG-2), recorded in §6 as arithmetic on a measured split cost.

**D-20 and D-21 are closed in #41 (three README commits, prose only) and their figures are rendered
from the logs since #43.** D-20: no artifact carried the 1.84% 500k CI spread, so #41 removed it and
printed the two triples PG-7 holds instead; #43 removed those too, because the page is now rendered
from that directory's logs alone and none of them carries a 500k CI reading. The triples stay in PG-7
(0.63% `47384348386`, 1.97% `47497980635`, each with its kB operands and its run id), which is the
artifact of record, and the page prints no 500k figure. D-21: both rung spreads are
`(max − min) ÷ min` over that tier's two `rlib` reps — 2.30% (195,604 ÷ 8,518,232) and 1.51%
(98,768 ÷ 6,558,884) — with the rule printed beside them, and `scripts/check_1m_baseline.py` now
re-derives both from the logs and fails if either BS-3/BS-5 row quotes a figure the page does not
print. The same pass fixed the sentence below them (BS-5): the `-Z time-passes` delta names `rlib`
rep 1 as its basis, says the reading sits inside the rep spread at both tiers, and bounds the two
arms' agreement by that spread rather than by "1%", which the page's own basis never supported.
