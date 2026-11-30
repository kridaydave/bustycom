# rustc numbers

rustc 1.97.1 (8bab26f4f 2026-07-14) · Intel(R) Core(TM) i3-1005G1 CPU @ 1.20GHz · 354 samples

A reproducible profile of rustc, cargo, clippy, rustdoc, rustfmt, and the code they produce. Medians, ranges, peak RSS, artifact sizes, and per-pass timings on one laptop.

## Headline

| Metric | Median | Context |
|---|---:|---|
| rustc startup | 20.7 ms | rustc --version, median |
| hello compile | 60.8 ms | default rustc, median |
| hello binary | 4.35 MB | unstripped |
| medium compile | 487.5 ms | 1.98 MB rlib, default |
| cold check | 9.74 s | 20-package tree |
| cold build | 13.21 s | 20-package tree |
| release build | 30.22 s | 20-package tree |
| single-file increment | 411.2 ms | one comment line added |

## Toolchain and host

| Property | Value |
|---|---|
| CPU | Intel(R) Core(TM) i3-1005G1 CPU @ 1.20GHz |
| Topology | 4 threads / 2 cores / 1 socket |
| Max clock | 3400.0000 MHz |
| Governor | powersave |
| Memory | 7910680 kB |
| Rust | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| LLVM | 22.1.6 |
| Host | x86_64-unknown-linux-gnu |
| Cargo | cargo 1.97.1 (c980f4866 2026-06-30) |
| Sysroot | /home/kriday/.rustup/toolchains/1.97.1-x86_64-unknown-linux-gnu |
| Toolchain size | 653.57 MB |
| std rlibs | 27 files, 34.11 MB |
| Targets | 322 triples, 133 host CPUs |
| Lint / -Z surface | 278 lint lines, 321 nightly -Z lines |

## Compiling hello world

7 runs per variant. Range is min–max.

| Configuration | Median | Range | CPU | RSS MB | Output |
|---|---:|---:|---:|---:|---:|
| default | 60.8 ms | 60.8–81.1 ms | 67.8 ms | 83.5 | 4.35 MB |
| opt0 | 61.0 ms | 60.8–81.4 ms | 64.7 ms | 83.4 | 4.35 MB |
| opt1 | 81.1 ms | 60.8–121.7 ms | 71.5 ms | 84.7 | 4.35 MB |
| opt2 | 81.4 ms | 60.7–121.5 ms | 72.3 ms | 84.7 | 4.35 MB |
| opt3 | 81.4 ms | 60.8–143.0 ms | 71.6 ms | 84.5 | 4.35 MB |
| opts | 81.3 ms | 60.7–122.1 ms | 74.4 ms | 84.3 | 4.35 MB |
| optz | 81.0 ms | 81.0–121.7 ms | 72.8 ms | 84.4 | 4.35 MB |
| debug1 | 81.3 ms | 61.0–101.6 ms | 73.1 ms | 84.0 | 4.36 MB |
| debug2 | 81.0 ms | 60.8–101.9 ms | 69.0 ms | 84.6 | 4.36 MB |
| debug2_strip | 60.9 ms | 60.8–101.0 ms | 57.0 ms | 84.9 | 343.06 KB |
| strip_symbols | 61.0 ms | 60.8–101.8 ms | 53.9 ms | 83.5 | 342.83 KB |
| cgu1 | 81.0 ms | 60.7–121.6 ms | 71.8 ms | 83.6 | 4.35 MB |
| cgu16 | 81.0 ms | 60.8–162.8 ms | 77.6 ms | 91.4 | 4.35 MB |
| lto_thin | 4.05 s | 3,364.9–4,437.4 ms | 5,280.0 ms | 183.2 | 2.22 MB |
| lto_fat | 3.56 s | 3,402.0–3,885.3 ms | 3,478.8 ms | 178.2 | 2.05 MB |
| native_o3 | 81.0 ms | 80.9–101.3 ms | 79.6 ms | 85.8 | 4.35 MB |
| panic_abort_o3 | 81.0 ms | 61.0–121.5 ms | 76.8 ms | 84.8 | 4.35 MB |
| emit_metadata | 40.8 ms | 40.6–42.1 ms | 24.0 ms | 67.7 | — |
| emit_llvm_ir | 40.9 ms | 40.7–82.1 ms | 31.7 ms | 82.9 | 7.46 KB |
| emit_asm | 41.0 ms | 40.7–62.7 ms | 32.2 ms | 82.6 | 9.44 KB |
| emit_obj | 41.2 ms | 40.8–63.1 ms | 31.2 ms | 82.4 | 5.66 KB |
| emit_dep_info | 40.8 ms | 20.6–83.4 ms | 21.1 ms | 51.7 | 144 B |

## Compiling a medium crate

3 runs per variant. Stats are for the rlib.

| Configuration | Median | Range | CPU | RSS MB | Output |
|---|---:|---:|---:|---:|---:|
| default | 487.5 ms | 411.9–2,825.4 ms | 650.1 ms | 181.3 | 1.98 MB |
| opt1 | 1.36 s | 1,173.9–1,912.2 ms | 3,036.6 ms | 172.4 | 1.32 MB |
| opt2 | 1.77 s | 1,424.8–2,861.4 ms | 3,629.1 ms | 180.9 | 1.23 MB |
| opt3 | 1.71 s | 1,358.2–3,224.1 ms | 3,937.6 ms | 179.8 | 1.20 MB |
| opts | 1.08 s | 1,073.4–1,088.0 ms | 2,575.5 ms | 173.4 | 1.21 MB |
| optz | 1.08 s | 1,025.4–1,324.2 ms | 2,229.7 ms | 172.9 | 1.18 MB |
| debug2 | 800.5 ms | 604.2–891.0 ms | 1,207.4 ms | 206.6 | 7.45 MB |
| cgu1 | 565.8 ms | 503.2–586.7 ms | 538.3 ms | 152.8 | 1.71 MB |
| cgu16 | 404.0 ms | 403.4–506.1 ms | 693.3 ms | 178.6 | 2.10 MB |
| lto_thin | 911.4 ms | 899.9–1,144.0 ms | 2,041.4 ms | 186.4 | 1.20 MB |
| lto_fat | 931.4 ms | 900.0–1,074.8 ms | 2,069.8 ms | 181.8 | 1.19 MB |
| native_o3 | 1.57 s | 1,511.1–1,617.4 ms | 3,877.1 ms | 182.4 | 1.33 MB |
| nightly_threads1 | 1.54 s | 980.0–2,109.9 ms | 851.6 ms | 161.9 | 1.99 MB |
| nightly_threads4 | 851.7 ms | 427.5–1,275.8 ms | 860.2 ms | 179.0 | 1.99 MB |
| emit_metadata | 201.7 ms | 181.5–202.0 ms | 178.1 ms | 116.9 | 175.29 KB |
| emit_llvm_ir | 444.9 ms | 382.8–484.0 ms | 375.9 ms | 155.5 | 2.74 MB |
| emit_asm | 523.9 ms | 463.1–606.2 ms | 516.4 ms | 152.8 | 2.41 MB |
| emit_obj | 463.3 ms | 443.1–544.5 ms | 453.5 ms | 152.6 | 794.94 KB |

## Where rustc spends time

Nightly -Z time-passes. Build wall: 617.6 ms. Nested passes overlap, so values are not additive. 778 type layouts were emitted (220.90 KB).

| Pass | ms | RSS MB |
|---|---:|---:|
| LLVM_passes | 149.2 | 136.7 |
| generate_crate_metadata | 146.5 | 153.8 |
| monomorphization_collector_graph_walk | 130.3 | 151.2 |
| codegen_crate | 127.4 | 180.5 |
| type_check_crate | 107.8 | 111.8 |
| codegen_to_LLVM_IR | 78.5 | 180.5 |
| MIR_checking | 73.9 | 125.5 |
| finish_ongoing_codegen | 26.7 | 133.1 |
| coherence_checking | 23.2 | 95.3 |
| compile_first_CGU_batch | 16.0 | 160.6 |
| macro_expand_crate | 14.8 | 66.9 |
| expand_crate | 14.8 | 66.9 |
| partition_and_assert_distinct_symbols | 10.2 | 152.4 |
| resolve_crate | 9.2 | 73.4 |
| late_resolve_crate | 7.5 | 73.1 |

## Cargo, clippy, rustdoc, rustfmt

| Workflow | Median | Range | CPU | RSS MB | Output |
|---|---:|---:|---:|---:|---:|
| cargo check · cold · check | 9.74 s | 8,921.2–10,556.3 ms | 19,848.9 ms | 256.2 | — |
| cargo build · cold · build | 13.21 s | 13,065.7–13,643.4 ms | 33,405.9 ms | 305.1 | — |
| cargo build --release · cold · release | 30.22 s | 23,737.0–36,705.1 ms | 68,070.3 ms | 305.7 | — |
| cargo build · no change · debug | 103.3 ms | 82.3–492.6 ms | 90.3 ms | 35.9 | — |
| cargo build · one file touched · debug | 411.2 ms | 285.7–613.6 ms | 388.7 ms | 140.1 | — |
| cargo test --no-run · warm deps · test | 6.41 s | 1,034.1–11,778.1 ms | 1,185.5 ms | 164.7 | — |
| test binary · run · warm | 21.9 ms | 20.7–262.5 ms | 3.7 ms | 9.0 | — |
| cargo doc --no-deps · warm deps · doc | 3.82 s | 637.0–7,003.6 ms | 5,175.4 ms | 251.1 | — |
| cargo clippy --all-targets · warm deps · clippy | 654.4 ms | 317.0–991.8 ms | 454.7 ms | 138.7 | — |
| cargo metadata --no-deps · no_deps | 40.6 ms | 20.5–282.4 ms | 21.4 ms | 20.4 | 2.19 KB |
| cargo fmt --check · app | 61.0 ms | 60.8–73.0 ms | 49.5 ms | 38.5 | — |
| cargo build --timings · cold · debug | 16.68 s | 16,681.4–16,681.4 ms | 33,823.5 ms | 308.4 | — |
| Rust driver startup · rustc_version | 20.7 ms | 20.5–261.4 ms | 14.8 ms | 30.4 | 36 B |
| Rust driver startup · rustc_sysroot | 20.7 ms | 20.6–21.4 ms | 16.5 ms | 34.8 | 64 B |
| Rust driver startup · rustc_cfg | 20.7 ms | 20.5–40.8 ms | 16.4 ms | 34.9 | 596 B |
| Rust driver startup · cargo_version | 20.7 ms | 20.6–21.5 ms | 11.6 ms | 15.2 | 36 B |
| rustdoc · medium crate · mid | 1.56 s | 546.4–2,578.0 ms | 464.6 ms | 231.9 | 3.90 MB |
| rustfmt · medium crate · mid | 41.9 ms | 41.1–81.0 ms | 28.1 ms | 40.4 | 12.18 KB |
| rustc · three-error file · three_errors | 40.7 ms | 40.6–705.9 ms | 33.0 ms | 108.8 | 1.04 KB |

## Generated code runtime

| Build | Runtime | Range | CPU | RSS MB |
|---|---:|---:|---:|---:|
| opt0 | 626.4 ms | 584.7–665.5 ms | 588.1 ms | 15.4 |
| opt2 | 282.6 ms | 263.8–282.7 ms | 249.9 ms | 15.4 |
| opt3 | 262.0 ms | 261.9–282.5 ms | 249.3 ms | 15.4 |
| native_o3 | 262.1 ms | 262.0–283.3 ms | 249.5 ms | 15.4 |

## Caveats

Host load average at start: 5.41. Governor: powersave. Two physical cores, powersave scaling, unrelated desktop work. Treat differences under ~10% as noise. The raw samples are in results/raw.csv. This is a broad profile, not every rustc query.
