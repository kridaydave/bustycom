# Claim ledger

Every number this repository states in prose, mapped to the artifact behind it. Built by walking
`results/`, `runs/` and CI artifacts — not by re-reading the prose.

**Master at audit time:** `8ef61c4` (2026-12-04, with the 1M tier merged in #16). **Host:** the device `poopmachine`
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

## 1. Harness self-checks

| Check | Command | Result (2026-12-04, `8ef61c4`) |
|---|---|---|
| `busty` self-test | `./busty selftest --json` | **186 ran, 0 failures, `ok: true`** |
| Harness unit tests | `python3 -m unittest discover -s harness/tests` | **186 tests, OK (7.5 s)** |
| flat-store tests | `cd experiments/flat-store && cargo test --offline` | **75 passed, 0 failed, 1 ignored** (6+15+19+10+16+3+6) |
| flat-store 1M synthetic | `cd experiments/flat-store && cargo test --offline --test bytes -- --ignored --nocapture` | `47.0 MB / 246 B per body`, `16.0 MB / 16.8 B per node`, `52.0 MB / 54.5 B per type` |

`./busty help --json` reports exit codes `0` (plan finished), `2` (bad input), `3` (budget
exhausted) — the README's unattended-contract claim.

## 2. README.md

Headline numbers are medians from `results/summary.csv` (354 rows in `results/raw.csv`, the same run).
All 12 were re-read; the full 63-row tables of `results/report.md` were checked cell by cell against
`summary.csv` (§3).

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
| RD-20 | `fixtures/tiers.json` names 10k, 100k, 500k, 1m | `fixtures/tiers.json` (seed 20261203, fanout 8, `ceiling_mb` 5500) | measured | `cat fixtures/tiers.json` |
| RD-21 | "a tenth of every hello and mid peak we have measured (**67.7-206.6 MB**)" | `summary.csv`: min peak over `hello_compile`∪`mid_compile` = **51.695** (`hello_compile/emit_dep_info`), max 206.559 (`mid_compile/debug2`) | measured — **number was wrong; corrected to 51.7-206.6 in this change** | `python3 -c "import csv;print(min(float(x['rss_med_mb']) for x in csv.DictReader(open('results/summary.csv')) if x['stage'] in ('hello_compile','mid_compile')))"` |
| RD-22 | process floor "30.4 MB for `rustc --version`" | `driver_startup/rustc_version`, `rss_med_mb` 30.367 | measured | same command, column `rss_med_mb` |
| RD-23 | floor is "36% of the default hello peak" | 30.367 / 83.492 = 36.4% | measured | arithmetic on RD-3, RD-22 |
| RD-24 | floor is "17% of mid's" | 30.367 / 181.262 = 16.8% | measured | arithmetic on RD-5, RD-22 |
| RD-25 | "10 x the floor is 304 MB" | 303.67 MB | measured | arithmetic |
| RD-26 | "`cargo build --timings` at 308.4 MB, just past 10 x floor" | `cargo_build_timings/debug`, `rss_med_mb` 308.355, n=1 | measured (n=1) | `... x['stage']=='cargo_build_timings' ...` |
| RD-27 | Built-in plans `quick, generated, compile, runtime, cargo, tools, numbers, costs, bench, full` | `./busty plans` (13 listed; 3 more: `codegen`, `costs-10x`, `meta`, documented further down) | measured | `./busty plans --json` |

`results/` artifacts are one run (`run-meta.json`: 2026-11-30, 359.9 s, 354 rows, load at end
12.68/9.75/8.40). The host was busy, so medians are quotable and single deltas under ~10% are not —
which is what the README and report already say.

## 3. results/report.md

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| RP-1 | Headline table, 8 rows (20.7 ms … 411.2 ms) | `results/key-numbers.json@e57ad07` + `summary.csv` | measured | the RD commands above; `cat results/key-numbers.json` |
| RP-2 | "354 samples" | see RD-18 | measured | see RD-18 |
| RP-3 | Toolchain table, 14 rows (CPU, topology, 3400 MHz, governor, 7,910,680 kB, rustc, LLVM, host, cargo, sysroot, toolchain 653.57 MB, std rlibs 27 / 34.11 MB, 322 triples, 133 CPUs, 278 lint lines, 321 `-Z` lines) | `results/inventory.json@e57ad07` | measured | `python3 -c "import json;d=json.load(open('results/inventory.json'));print(d['toolchain_bytes'],d['sysroot_rlib_count'],d['target_list_count'],d['lint_help_lines'])"` |
| RP-4 | Compiling-hello table, **22 rows × 6 columns** | `summary.csv` `hello_compile` | measured — every cell re-checked against `summary.csv` (median, min, max, CPU, RSS, output bytes) | see §8 `verify-report-tables` |
| RP-5 | Compiling-medium table, **18 rows × 6 columns** | `summary.csv` `mid_compile` | measured — every cell re-checked | §8 |
| RP-6 | "Build wall: 617.6 ms" | `results/phases.json@e57ad07` `wall_ms` 617.562 | measured | `python3 -c "import json;print(json.load(open('results/phases.json'))['wall_ms'])"` |
| RP-7 | "778 type layouts were emitted (220.90 KB)" | see RD-17 | measured | see RD-17 |
| RP-8 | Pass table, **15 rows** (LLVM_passes 149.2 ms/136.7 MB … late_resolve_crate 7.5 ms/73.1 MB) | `phases.json` `passes[]` (`seconds`, `rss_end_mb`) | measured — all 15 rows re-checked | §8 |
| RP-9 | Cargo/clippy/rustdoc/rustfmt table, **19 rows × 6 columns** | `summary.csv` | measured — every cell re-checked | §8 |
| RP-10 | Generated-code runtime table, 4 rows | `summary.csv` `workload_runtime` | measured | §8 |
| RP-11 | "20-package tree" (context for the cold builds) | `results/cargo-timings.json@e57ad07` `package_count_from_tree` 20 | measured | `python3 -c "import json;print(json.load(open('results/cargo-timings.json'))['package_count_from_tree'])"` |
| RP-12 | Caveat "Host load average at start: 5.41" | `inventory.json` `load["1min"]` 5.409 | measured | `python3 -c "import json;print(json.load(open('results/inventory.json'))['load'])"` |

`report.html` is generated from the same data by `scripts/report.py`; no number in it was
independently claimed and no hand edit was found.

## 4. experiments/flat-store/README.md

The claims block (lines 73–107) is machine-rendered from the `memory` job's
`real/real-source.json` and re-derived by `scripts/check_claims.py`. That check was run against the
artifact of run **47384348386**, head `4acad88` — the tree the merge `8ef61c4` carries (both are
`6b0acb1`) — artifact `busty-memory-bed2ee54f70a0a50269c9728df1b9ecdeea100e9`:

```bash
gh run download 47384348386 -n busty-memory-bed2ee54f70a0a50269c9728df1b9ecdeea100e9 -D /tmp/m
python3 scripts/check_claims.py --artifact /tmp/m/memory/real/real-source.json
# {"ok": true, "ok_real": true, "ok_tier": true, "tier_gate": "measured", "points": 12, "claims_lines": 33, "failed": []}
```

So every number inside those markers is byte-for-byte the artifact's re-derivation, **including a
measured 1,000,000-line tier point** (8,570 files, 25,541,619 source bytes, 4,972,031 HIR nodes,
104,526 bodies). What that does **not** establish is the real-crate row: the largest real crate is
66,034 lines, so that row stays a fit — see FS-6.

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| FS-1 | "cargo test — 75 tests, ~2 s" | ran here: 75 passed, 1 ignored | measured | `cd experiments/flat-store && cargo test --offline` |
| FS-2 | `size_of` table, 14 rows (TyData 24 B … SourceFile 8 B) | `tests/bytes.rs` prints them; re-ran here and matched | measured | `cd experiments/flat-store && cargo test --offline --test bytes -- --nocapture` |
| FS-3 | "body arenas **47.0 MB over 200k bodies = 246 B/body**" | ignored 1M test, re-ran here: 47.0 MB / 246 B per body | measured (synthetic test) | `cargo test --offline --test bytes -- --ignored --nocapture` |
| FS-4 | "HIR arena **16.0 MB over 1M nodes = 16.8 B/node**" | same test: 16.0 MB, 16.8 B/node (16 B row + capacity slack) | measured (synthetic test) | same |
| FS-5 | "type arena + interner **52.0 MB over 1M types = 54.5 B/type**" | same test: 52.0 MB, 54.5 B/type (24 B slot) | measured (synthetic test) | same |
| FS-6 | The fit table's **tier** rows, 4: 86.22 / 86.61 / 113.59 / 113.98 MB at 1M | `real-source.json` of run 47384348386: `verdict.fits`, `total_mb`; the 1M tier point is `points[label=1m]` | **measured** at 1,000,000 lines (`tier_gate: "measured"`, 4,972,031 HIR nodes over 8,570 files) | `python3 -c "import json;d=json.load(open('/tmp/m/memory/real/real-source.json'));[print(s['shape'],s['basis'],s['total_mb']) for k in ('real','tier') for s in d['verdict']['fits'][k]]"` |
| FS-6b | The fit table's **real-crate** rows, 4: 43.99 / 44.38 / 54.65 / 55.04 MB at 1M | same artifact, `verdict.fits.real` | **extrapolated 15.1×** from the largest rung (`regex-automata-0.4.19`, 66,034 lines); the README labels the row "extrapolated 15.1x" and prints the backtest (+26.11% through the origin) | same command, `fits['real']` |
| FS-7 | "0.01 + 3.15 + 28.39 + 2.99 + 0.13 + 4.94 + 1.41 = 41.02, + 2.96 metadata = **43.99 MB**" | same artifact, `per_arena_mb` of real/scaled/model | measured (arithmetic on the artifact) | python one-liner summing `per_arena_mb` |
| FS-8 | "the scaled HIR arena drives 65% of it" | `verdict.fits.real[scaled/model].drives_share` = 0.6455 | measured (arithmetic) | same artifact, `drives_share` |
| FS-9 | "tier's seven rows at 1,000,000 lines are measured … sum to 83.26 before metadata" (0.07 + 8.29 + 52.18 + 3.41 + 0.00 + 14.00 + 5.31) | same artifact, tier/scaled, `per_arena_mb` | measured (arithmetic on the measured point) | same artifact, `per_arena_mb` |
| FS-10 | "52.18 MB committed against 52.18 MB live measured at that rung … slack 0.0% at 10k, 100k, 500k, 1m" | `hir_slack_pct` 0.00 at all four rungs; `hir_len_bytes == hir_capacity_bytes` 79,552,496 at 1M | measured | same artifact, `verdict.hir_slack.points[]` |
| FS-11 | "Types: 12,204–123,339 declared types per MLOC (median 72,108; pooled 33,171) at 76.5–92.9 B per declared type (median 89.2; pooled 90.1)" | `real-source.json` points (`store.types`, `type_arena_bytes`) over the 8 real crates | measured over 8 crates; the pooled pair is a fit | §8 `types-per-mloc` |
| FS-12 | "The pooled pair multiplies to 2.99 MB at 1M lines" | 33,171/MLOC × 90.1 B = 2.99 MB | extrapolated (fit product) | arithmetic |
| FS-13 | "under the 96 MB the budget model assumed for its 3M monomorphised types" | 3M × 32 B = 96 MB — a model assumption, not a measurement | extrapolated (model) | arithmetic |
| FS-14 | metadata model basis "48 B index row over a 1–3 KB on-disk item gives 0.99–2.96 MB" | artifact `metadata.bases.model` (`index_mb` [0.99, 2.96]) | extrapolated (model) | same artifact, `metadata.bases` |
| FS-15 | "the measured on-disk **904 B/item** gives **3.36 MB**, 5.3% of libcore's 63.2 MB" | artifact `metadata.measured_on_disk` — 6 `.rmeta` files, `bytes_per_item_on_disk` 903.95, `index_mb` 3.36, `resident_fraction` 0.0531 | measured (6 crates) + arithmetic | same |
| FS-16 | "`MB` is 10^6 bytes, the unit BUST-11's 63.2 MB `libcore.rmeta` is in" | no in-repo artifact; BUST-11 (`reports/i1-type-index.md`, Busting Bro drive) | unverified in repo — verified by `-Zprint-type-sizes` / `du` on libcore in BUST-11 | would need the BUST-11 measurement committed, or `ls -l $(rustc --print sysroot)/lib/rustlib/*/lib/libcore-*.rmeta` |
| FS-17 | "distinct monomorphised types run ~22 per 1,000 lines, so the global type index is **~15–29 MB at 1M lines**", "176,855 lines, six crates", "~194 MB index model" | BUST-11, external to the repo | unverified in repo | re-run `-Zprint-type-sizes` over the same six crates and commit the CSV |
| FS-18 | "The budget is two results … `ok_real` … required `memory` job enforces it" | artifact `ok_real: true`, `ok_tier: true`; `.github/workflows/busty.yml` | measured | the `check_claims` command above |
| FS-19 | "The RSS test allocates a 64 MB statement table and asserts the process RSS falls" | `experiments/flat-store/tests/truncate.rs`, part of the 75 passing tests | measured | `cargo test --offline --test truncate` |
| FS-20 | "the **~150 MB budget**" | `ceiling_mb` 150.0 in `real-source.json`; the *bar* it stands in for is 831.9–851.0 MB (PG-2) | measured as a value, **but not the 10× bar** — see §7 D-9 | same artifact, `ceiling_mb` |

The three sentences that contradicted the same block at `79a57bc` ("over by -35.95", "missed at the
tier density", "`memory-tier` stays red") are gone at `8ef61c4`: the generator now derives the sign
and the gate sentence from `ok_real`/`ok_tier` and the block re-renders, which is why
`check_claims.py` exits 0. Defects D-1 to D-3 record the history.

## 5. experiments/flat-bundle/README.md

| # | Claim as worded | Artifact | Status | Reproduce |
|---|---|---|---|---|
| FB-1 | dump is "`[header 32 B][index 40 B/item]`" | `bundle/src/format.rs` `HEADER_BYTES = 32`, `ENTRY_BYTES = 40` | measured | `grep -n HEADER_BYTES experiments/flat-bundle/bundle/src/format.rs` (and `ENTRY_BYTES`) |
| FB-2 | "the 10 ms whole-tree VmRSS sampler in `harness/core/sampler.py`" | `DEFAULT_INTERVAL_S = 0.010` | measured | `grep -n DEFAULT_INTERVAL_S harness/core/sampler.py` |
| FB-3 | "`P/X = W (1 + K) / n` (plus the process floor)" | algebra; consistent with the m5 grid's shape | derived | `cat ~/.capy/drive/captain-busting-bro/reports/m5-flat-bundle.md` §4–§5 |
| FB-4 | "`39 MB` of LLVM state per module against a `~9 MB` MIR share is `K ≈ 4.3`" | M2's numbers are 39 MB LLVM and a **7.4 MB** MIR share (`(X − floor)/16`); ARITHMETIC DEFECT D-4 | unverified in repo (M2 external) | `grep -n "39 MB" ~/.capy/drive/captain-busting-bro/reports/m5-flat-bundle.md`; `grep -n "7.4 MB"` same file |
| FB-5 | "this stand-in measures `K ≈ 0.4`" | no in-repo artifact (`out/` is gitignored); the m5 report reads the same prototype as `0.88×` and "`K ≈ 0`" | unverified in repo — contradicts the only report that measured it | re-run `python3 scripts/sweep.py --items 1,16,64,256 --workers 1,2,4 --reps 3` and commit the JSON |
| FB-6 | the grid "4 item counts x 3 worker counts x 2 arms, median of 3" and the crossover "1,2,4,8,16 × 1,2,4" | m5 report §4–§5 tables (24 + 15 rows), external | measured (external evidence) | same as FB-5 |
| FB-7 | "`n* ≈ 10 < 16`" / "`n* ≈ 21 > 16`" | arithmetic from M2's 17–21 MB and 39 MB per worker | extrapolated (external inputs) | same |

## 6. Programme numbers quoted outside the repo

These are the numbers Kriday is shown. Only PG-4 (as 86.61 / 113.98 MB) now appears in a README; the rest are programme figures outside the four docs this ledger covers.

| # | Claim as worded | Artifact | Status | What would verify it |
|---|---|---|---|---|
| PG-1 | rustc at 1M lines peaks **8,318.6–8,509.6 MB** (`ru_maxrss` 8,518,232 / 8,713,836 kB, exit 0 both) | PR **#19** branch `d56ba06`, `experiments/1m-baseline/logs/04-1m-rlib-rep1.log`, `04b-1m-rlib-rep2.log`; fixture digest `cc9105bc…` | **measured**, but **not on master** — until #19 merges this is unverified from a master checkout | `gh api repos/kridaydave/bustycom/contents/experiments/1m-baseline/logs/04b-1m-rlib-rep2.log?ref=d56ba06 --jq .content > /tmp/c; python3 -c "import base64;print(base64.b64decode(open('/tmp/c').read()).decode())"` |
| PG-2 | "the 10× bar at 1M is ~832–851 MB" | 8,318.6 / 10 and 8,509.6 / 10 → **831.9–851.0 MB** | derived (arithmetic on PG-1) | same |
| PG-3 | 1M fixture is the repository's generator, byte-identical on both machines (8,570 files, 1,000,000 lines, 25,541,624 B, tree `cc9105bc…`) | re-rendered **on this device** during the audit: 8,570 files, 1,000,000 lines, tree `cc9105bc391c117fd3d42b92220c75a85f1c2c63ce28d88e0892d53d6b37b816` | measured | `python3 scripts/gen_fixture.py --lines 1000000 --out /tmp/f1m && cd /tmp/f1m && find . -name '*.rs' > /tmp/l && LC_ALL=C sort /tmp/l -o /tmp/l && xargs sha256sum < /tmp/l > /tmp/h && sha256sum /tmp/h` |
| PG-4 | "flat store at 1M is **119–130 MB**" | **withdrawn.** At `8ef61c4` the tier rung is measured: **86.61 MB** scaled (measured metadata basis; 86.22 model) and **113.98 MB** with a path row per node (113.59 model), 4,972,031 HIR nodes over 8,570 files — run 47384348386, `busty-memory-bed2ee54…`, `memory/real/real-source.json`, `verdict.fits.tier` | **withdrawn — replaced by the measured 86.61 / 113.98 MB** (119.42 MB was a path-row fit at `e05bc5b`; 130.65 MB was the pre-#14 total at `57e9452`) | `python3 -c "import json;d=json.load(open('/tmp/m/memory/real/real-source.json'));[print(s['shape'],s['basis'],s['total_mb'],s['total_live_mb']) for s in d['verdict']['fits']['tier']['scaled']+d['verdict']['fits']['tier']['unscaled']]"` |
| PG-5 | "honest current ratio **45–55×**, storage only" | **withdrawn, not merely unverified.** It came from the extrapolated ladder that #16 (`8ef61c4`) replaced with a measured rung; no artifact reproduces it. The artifact-backed ratios are PG-6 | **withdrawn** | — |
| PG-6 | store row ÷ rustc peak at 1M, **MiB on both sides** | store rows are decimal MB, so each is ÷ 1.048576 first: scaled reserved 86.61 MB = **82.60 MiB → 100.7–103.0×**; scaled live 82.73 MB = **78.90 MiB → 105.4–107.9×**; path-per-row reserved 113.98 MB = **108.70 MiB → 76.5–78.3×**; path live 110.10 MB = **105.00 MiB → 79.2–81.0×**. Peak 8,318.6–8,509.6 MiB (PG-1). **Store only — no type-checking or codegen** | **measured** on the store side (PG-4 artifact), **measured** on the peak side — but the peak artifact is on PR #19's branch, so this ratio is only fully in-repo once #19 merges | `python3 -c "lo,hi=8318.6,8509.6;[print(round(lo/(mb*1e6/2**20),1),round(hi/(mb*1e6/2**20),1)) for mb in (86.61,82.73,113.98,110.10)]"` |
| PG-7 | "500k CI peak 5,015.6 MB" | run 47384348386 `memory/gate.json` `slope.rlib.points[500k].rss_kb` 5,147,712 = **5,027.1 MB** at 500,000 lines; 5,015.6 MB is BUST-10's reading on an earlier head | measured, head-specific — quote the head | `gh run download 47384348386 -n busty-memory-bed2ee54… -D /tmp/m && python3 -c "import json;print(json.load(open('/tmp/m/memory/gate.json'))['slope']['rlib']['points'])"` |
| PG-8 | the rustc 1M tier is declined on a CI runner | run 47384348386 `memory/gate.json` `declined.1m`: "projected 9924.8 MB from the measured 5027.1 MB at 500000 lines, above the 5500 MB ceiling". The measured Colab figure (PG-1) is 8,318.6–8,509.6 MB, so the projection is 16.6–19.3% high — the verdict (does not fit 5.5 GB) is right, the size it argues for is not | measured | same |

**No storage result on master is a compiler result.** Every store figure here is arenas only — no
type-checking, no MIR, no codegen — and none of them may be written next to rustc parity until the
equivalence gate (PR #18) passes.

## 7. Defects found

| # | Where | What | Disposition |
|---|---|---|---|
| D-1 | `experiments/flat-store/README.md` | "with a path row per node 114.05 MB … **over by -35.95**" — the sign was computed into the text; 150 − 114.05 is *under* by 35.95 | **fixed on master at `8ef61c4`**: the generator derives the sign and the block re-renders (`check_claims.py` exit 0) |
| D-2 | same | "the budget is met at the real-source density and **missed at the tier density**" — the artifact had both fits under 150 MB | **fixed on master at `8ef61c4`**; the block now reads "under the 150 MB budget by 36.02" |
| D-3 | same | "`memory-tier` … **stays red** until that shape is fixed" — the artifact said `ok_tier: true`; `#16` moved the tier gate into the required `memory` job and the sentence is gone | **fixed on master at `8ef61c4`** |
| D-4 | `experiments/flat-bundle/README.md` | "39 MB … against a `~9 MB` MIR share is `K ≈ 4.3`": 39/9 = 4.3 is `1+K`, so that pairing gives `K ≈ 3.3`; the M2 report it cites uses a **7.4 MB** share, where 39/7.4 = 5.3 and `K ≈ 4.3` holds | wording only — not touched here (the flat-store/bundle READMEs are being edited in #19). `K ≈ 4.3` stands; the "~9 MB" does not |
| D-5 | `experiments/flat-bundle/README.md` | "this stand-in measures `K ≈ 0.4`" — no artifact in the repo, and the m5 report reads `0.88×` / "`K ≈ 0`" for the same code | unverified; needs the sweep JSON committed |
| D-6 | `README.md` | "a tenth of every hello and mid peak we have measured (67.7-206.6 MB)" — the artifact minimum is **51.7 MB** (`hello_compile/emit_dep_info`); 67.7 is `hello/emit_metadata`, the smallest *default-flag* peak | **corrected in this change** to 51.7-206.6 MB (the floor argument is unaffected: a tenth of 51.7 MB is still under the 30.4 MB floor) |
| D-7 | PR #19 `experiments/1m-baseline/README.md` | "8,713,836 kB ÷ 1024 is **8,510.6 MB**" — it is **8,509.6 MB** (1024 × 8509 = 8,713,216, remainder 620). The same error moves the bar's top from 851.0 to 851.1 | open PR, not this thread's to edit: flagged to the Captain for #19 |
| D-8 | §6 PG-5 | the 45–55× ratio had no artifact and is withdrawn by #16 (`8ef61c4`); do not quote it | record only; PG-6 carries the replacement |
| D-9 | `experiments/flat-store/README.md` | every fit is graded against the 150 MB target without saying that the target is ~5.5× stricter than the 831.9–851.0 MB bar a 10× goal sets, so "closest to the budget" reads as "closest to failing 10×" | PR #19 adds the budget-versus-bar paragraph; until it merges, quote the bar with any 150 MB comparison |

## 8. Reusable reproduction commands

`results/report.md` — regenerate it from the committed CSVs:

```bash
python3 scripts/report.py && git diff --stat results/report.md results/report.html
```

At `8ef61c4` (and at `79a57bc`) this rewrote `report.md` **byte-identically** and changed only the generated timestamp
in `report.html`, so every number in the report is the generator's reading of `results/*.csv`, not a
hand edit.

In addition, every row of the four numeric tables (63 rows: 22 hello, 18 medium, 19 cargo, 4 runtime)
and the 15-row pass table was parsed and compared cell by cell against `results/summary.csv` and
`results/phases.json` on median, min, max, CPU, max RSS and output bytes: **0 mismatches**. That
checker was a `python3 -` heredoc in the audit and is not committed (this change is docs-only); the
regeneration above is its committed-artifact equivalent.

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
| 47387123467 | `8ef61c4` | `busty-memory-8ef61c4…` | the merge commit's own run; its `memory` job re-measures the same rung and was still running when this ledger was written, so nothing here depends on it |

## Counts

| Section | measured | extrapolated | unverified | withdrawn |
|---|---:|---:|---:|---:|
| README.md (27 rows) | 27 (one number corrected, D-6) | 0 | 0 | 0 |
| results/report.md (12 rows, covering 100 table rows) | 12 | 0 | 0 | 0 |
| flat-store README (21 rows) | 15 | 4 (FS-6b, FS-12, FS-13, FS-14) | 2 (FS-16, FS-17) | 0 |
| flat-bundle README (7 rows) | 2 | 2 (FB-3, FB-7) | 3 (FB-4, FB-5, FB-6 as a grid) | 0 |
| programme numbers (8 rows) | 5 (PG-1 is measured on #19's branch, not master; PG-3, PG-6, PG-7, PG-8) | 1 (PG-2) | 0 | 2 (PG-4, PG-5) |
| **total** | **61** | **7** | **5** | **2** |

Nothing in `results/` failed reproduction. Nothing in the flat-store's synthetic tests failed. The
only number that failed reproduction as worded was README's 67.7 MB lower bound (D-6, corrected); the
45–55× ratio is withdrawn (PG-5, replaced by PG-6); and open PR #19 still carries one arithmetic slip
(D-7).
