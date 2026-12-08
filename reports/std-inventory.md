# The std surface blueline and its tree actually use

Everything below is counted from source, not remembered. The object is `kridaydave/blueline` at
`aeb21c7` (`Cargo.lock` sha256 `18ca91c2…`, checked against the census's own digest) and the
138 crates its host build compiles —
the same pinned tree and the same compiled set as [the compatibility inventory](../docs/compat-inventory.md).
The extractor follows the `mod` declarations of each crate from its crate roots, so a file a
cfg'd-out `mod` never loads is never read; it blanks comments and every string/char/raw-string
literal; it blanks `#[cfg(...)]` items false on `x86_64-unknown-linux-gnu`, evaluating the predicate
on the unblanked text against each crate's recorded features; then it parses `use` trees to their
leaf paths and matches `std::`/`core::`/`alloc::` paths outside them. One **reference** is one
`use`-tree leaf or one qualified path at a use site.

| basis | value |
|---|---|
| crates compiled / scanned | 138 |
| distinct std paths | 556 |
| references | 5,831 |
| references by root | `core::` 2,581 · `std::` 2,735 · `alloc::` 515 |
| crates naming at least one `std::` path | 85 (53 are `core`/`alloc` only) |
| items used by exactly one crate / by ≥10 crates / by ≥30 | 226 / 67 / 5 |

## 1. The surface, by group

| group | distinct items | references | crates needing ≥1 | blueline |
|---|---:|---:|---:|---:|
| core traits | 149 | 1,568 | 105 | 5 items / 15 refs |
| formatting | 25 | 1,190 | 97 | 4 items / 16 refs |
| io/fs | 66 | 867 | 43 | 33 items / 166 refs |
| mem/slice/str/num | 105 | 620 | 92 | 3 items / 10 refs |
| alloc types | 25 | 519 | 56 | 0 items / 0 refs |
| ffi | 44 | 341 | 55 | 0 items / 0 refs |
| os | 48 | 244 | 50 | 17 items / 59 refs |
| sync | 39 | 194 | 45 | 11 items / 21 refs |
| collections | 20 | 118 | 33 | 4 items / 29 refs |
| time | 8 | 89 | 14 | 4 items / 48 refs |
| panics & macros | 14 | 47 | 13 | 0 items / 0 refs |
| thread | 10 | 28 | 9 | 6 items / 12 refs |
| residual (extractor artifacts) | 3 | 6 | 4 | 0 items / 0 refs |
| **all** | **556** | **5,831** | **138** | **87 items / 376 refs** |

Read the columns against each other. **Formatting is the widest surface** — 97 of
138 crates name a `fmt` path, and its items lead §2 — while **`io/fs` is the deepest**,
867 references, 166 of them blueline's own. **`alloc types`** (`Vec`,
`Box`, `String`, `Cow`) is the part every crate gets without naming it: 56 still name it
explicitly. **`ffi`** is `std::ffi::OsStr`/`OsString` plus `core::ptr::addr_of*`, 341
references, and blueline itself names none of it. The `residual` row is 3 keys and is not
surface: `miniz_oxide` has an internal module called `core`, so its `core::State` is not std's.

## 2. The most expensive items

Ranked by the sum of their rank on references and on crate breadth, so an item used once by thirty
crates outranks one used fifty times by one crate.

| item | group | refs | crates | in blueline |
|---|---:|---:|---:|---:|
| `core::fmt` | formatting | 196 | 48 | — |
| `core::fmt::Debug` | formatting | 171 | 32 | — |
| `core::marker::PhantomData` | core traits | 154 | 32 | — |
| `core::fmt::Result` | formatting | 158 | 29 | — |
| `core::fmt::Formatter` | formatting | 119 | 32 | — |
| `alloc::vec::Vec` | alloc types | 151 | 25 | — |
| `std::path::Path` | io/fs | 98 | 27 | 26 |
| `core::mem` | mem/slice/str/num | 70 | 30 | — |
| `core::fmt::Display` | formatting | 93 | 23 | — |
| `std::fmt` | formatting | 74 | 26 | — |
| `alloc::boxed::Box` | alloc types | 98 | 20 | — |
| `std::path::PathBuf` | io/fs | 86 | 23 | 24 |
| `std::error::Error` | core traits | 62 | 27 | 5 |
| `core::cmp::Ordering` | core traits | 77 | 22 | — |
| `std::io` | io/fs | 75 | 23 | — |
| `std::ffi::OsStr` | ffi | 105 | 17 | — |
| `alloc::string::String` | alloc types | 60 | 23 | — |
| `core::ops::Deref` | core traits | 55 | 24 | — |
| `std::fmt::Display` | formatting | 76 | 17 | 7 |
| `std::io::Write` | io/fs | 81 | 16 | 7 |

The tail is long and cheap: 226 of the 556 items appear in exactly one crate, and §2's top
ten are 22.0% of all references. A plan that ships §2's list plus the group floors has
covered most of the tree's surface; the last few hundred items cost one crate each.

## 3. The minimum set that makes blueline's own crate type-check

blueline's 35 source files (49,158 lines) name 87 distinct std paths in
376 references. That is its *increment* — the tree floor in §1 is the prerequisite, since
blueline cannot type-check before its dependencies do. 20 of the 87 are used by
no dependency at all, which makes them blueline-specific work: `std::env::current_exe`, `std::env::split_paths`, `std::env::vars_os`, `std::fs::read`, `std::fs::read_dir`, `std::fs::symlink_metadata`, `std::fs::write`, `std::io::stdin`, `std::iter::Peekable`, `std::os::unix::process::CommandExt`, `std::os::unix::process::ExitStatusExt`, `std::process::ExitStatus`, `std::sync::PoisonError`, `std::sync::mpsc::Receiver`, `std::sync::mpsc::RecvTimeoutError`, `std::sync::mpsc::channel`, `std::thread::JoinHandle`, `std::thread::available_parallelism`, `std::thread::scope`, `std::thread::spawn`.

| item | refs |
|---|---:|
| `std::path::Path` | 26 |
| `std::path::PathBuf` | 24 |
| `std::time::Duration` | 24 |
| `std::io::Read` | 18 |
| `std::process::exit` | 15 |
| `std::collections::HashMap` | 14 |
| `std::env::var` | 11 |
| `std::collections::BTreeMap` | 10 |
| `std::io::ErrorKind` | 9 |
| `std::time::SystemTime` | 9 |
| `std::time::UNIX_EPOCH` | 9 |
| `std::io::stdin` | 8 |
| `std::io::stdout` | 8 |
| `std::os::unix::fs::PermissionsExt` | 8 |
| `std::cmp::Ordering` | 7 |
| `std::fmt::Display` | 7 |
| `std::fs::read_to_string` | 7 |
| `std::io::Error` | 7 |
| `std::io::Write` | 7 |
| `std::io::Result` | 6 |
| `std::sync::Mutex` | 6 |
| `std::time::Instant` | 6 |
| `std::env::var_os` | 5 |
| `std::error::Error` | 5 |
| `std::fs` | 5 |
| `std::fs::metadata` | 5 |
| `std::str::from_utf8` | 5 |
| `std::fmt::Formatter` | 4 |
| `std::fmt::Result` | 4 |
| `std::mem::take` | 4 |
| `std::net::IpAddr` | 4 |
| `std::process::Command` | 4 |
| `std::thread::sleep` | 4 |
| `std::thread::spawn` | 4 |
| `std::collections::HashSet` | 3 |
| `std::fs::create_dir_all` | 3 |
| `std::fs::remove_file` | 3 |
| `std::process::Stdio` | 3 |
| `std::cell::Cell` | 2 |
| `std::collections::BTreeSet` | 2 |
| `std::env::current_exe` | 2 |
| `std::env::vars_os` | 2 |
| `std::fs::File` | 2 |
| `std::fs::Permissions` | 2 |
| `std::fs::read_dir` | 2 |
| `std::fs::write` | 2 |
| `std::io::BufRead` | 2 |
| `std::io::IsTerminal` | 2 |
| `std::net::SocketAddr` | 2 |
| `std::net::ToSocketAddrs` | 2 |
| `std::rc::Rc` | 2 |
| `std::sync::Arc` | 2 |
| `std::sync::mpsc::RecvTimeoutError` | 2 |
| `std::sync::mpsc::channel` | 2 |
| `std::any::Any` | 1 |
| `std::cell::RefCell` | 1 |
| `std::cmp::Reverse` | 1 |
| `std::env::args_os` | 1 |
| `std::env::split_paths` | 1 |
| `std::fmt::Debug` | 1 |
| `std::fs::OpenOptions` | 1 |
| `std::fs::read` | 1 |
| `std::fs::set_permissions` | 1 |
| `std::fs::symlink_metadata` | 1 |
| `std::io::BufReader` | 1 |
| `std::io::Cursor` | 1 |
| `std::io::stderr` | 1 |
| `std::iter::Peekable` | 1 |
| `std::net::Ipv4Addr` | 1 |
| `std::net::TcpListener` | 1 |
| `std::os::unix::fs::DirBuilderExt` | 1 |
| `std::os::unix::fs::MetadataExt` | 1 |
| `std::os::unix::fs::OpenOptionsExt` | 1 |
| `std::os::unix::process::CommandExt` | 1 |
| `std::os::unix::process::ExitStatusExt` | 1 |
| `std::path::Component` | 1 |
| `std::process::Child` | 1 |
| `std::process::ExitStatus` | 1 |
| `std::str::Chars` | 1 |
| `std::sync::PoisonError` | 1 |
| `std::sync::atomic::AtomicUsize` | 1 |
| `std::sync::atomic::Ordering` | 1 |
| `std::sync::mpsc::Receiver` | 1 |
| `std::thread` | 1 |
| `std::thread::JoinHandle` | 1 |
| `std::thread::available_parallelism` | 1 |
| `std::thread::scope` | 1 |

## 4. Proposed build order

Two orderings. The first ships whole groups, in an order I chose — cheap floor first, socket-level
last — and the coverage it prints is mechanical: *crates that compile once this stage and everything
above it is in place*. The second is the tree's own dependency levels and needs no judgement at all.

| stage | group | items | references | crates compilable | of 138 | cumulative items |
|---|---:|---:|---:|---:|---:|---:|
| 1 | core traits | 149 | 1,568 | 13 | 9.4% | 149 |
| 2 | alloc types | 25 | 519 | 14 | 10.1% | 174 |
| 3 | mem/slice/str/num | 105 | 620 | 15 | 10.9% | 279 |
| 4 | formatting | 25 | 1,190 | 33 | 23.9% | 304 |
| 5 | collections | 20 | 118 | 45 | 32.6% | 324 |
| 6 | ffi | 44 | 341 | 57 | 41.3% | 368 |
| 7 | io/fs | 66 | 867 | 62 | 44.9% | 434 |
| 8 | os | 48 | 244 | 84 | 60.9% | 482 |
| 9 | time | 8 | 89 | 87 | 63.0% | 490 |
| 10 | sync | 39 | 194 | 115 | 83.3% | 529 |
| 11 | thread | 10 | 28 | 121 | 87.7% | 539 |
| 12 | panics & macros | 14 | 47 | 134 | 97.1% | 553 |
| 13 | residual (extractor artifacts) | 3 | 6 | 138 | 100.0% | 556 |

`sync` is the hinge: 28 crates are waiting on `Atomic*`, `Mutex`, `Arc` and `OnceLock` as
their last blocker, more than any other group. `panics & macros` looks trivial (14 items)
and is the last real gate for 13 crates — `catch_unwind`, `panic::Location`, `assert!` and
`concat!`. The last stage adds no surface at all: it is the 3 artifact keys of §1.

| level | crates | new items | cumulative | first crates |
|---|---:|---:|---:|---:|
| 0 | 55 | 290 | 290 | `adler2-2.0.1`, `anstyle-1.0.14`, `anstyle-query-1.1.5` |
| 1 | 20 | 84 | 374 | `anstyle-parse-1.0.0`, `cc-1.4.2`, `cpufeatures-0.2.17` |
| 2 | 14 | 37 | 411 | `anstream-1.0.0`, `block-buffer-0.10.4`, `crypto-common-0.1.7` |
| 3 | 16 | 78 | 489 | `clap_builder-4.6.7`, `clap_derive-4.6.7`, `crossterm-0.29.0` |
| 4 | 10 | 22 | 511 | `clap-4.6.7`, `comfy-table-7.2.2`, `enumflags2-0.7.12` |
| 5 | 3 | 2 | 513 | `landlock-0.4.7`, `serde-1.0.229`, `zerofrom-0.1.8` |
| 6 | 4 | 3 | 516 | `serde_json-1.0.152`, `serde_spanned-0.6.9`, `toml_datetime-0.6.11` |
| 7 | 3 | 2 | 518 | `toml_edit-0.22.27`, `zerotrie-0.2.4`, `zerovec-0.11.6` |
| 8 | 3 | 3 | 521 | `potential_utf-0.1.5`, `tinystr-0.8.3`, `toml-0.8.23` |
| 9 | 2 | 0 | 521 | `icu_collections-2.2.0`, `icu_locale_core-2.2.0` |
| 10 | 1 | 1 | 522 | `icu_provider-2.2.0` |
| 11 | 1 | 0 | 522 | `icu_properties-2.2.0` |
| 12 | 1 | 3 | 525 | `icu_normalizer-2.2.0` |
| 13 | 1 | 0 | 525 | `idna_adapter-1.2.2` |
| 14 | 1 | 0 | 525 | `idna-1.1.0` |
| 15 | 1 | 3 | 528 | `url-2.5.9` |
| 16 | 1 | 8 | 536 | `ureq-2.12.1` |
| 17 | 1 | 20 | 556 | `blueline-0.4.0` |

Levels 10-17 add 35 items between them for 8 crates — `icu_provider`, `icu_properties`, `icu_normalizer`, `idna_adapter`, `idna`, `url`, `ureq`, `blueline`; that tail is where "compile the whole tree" stops being cheap per crate and stays small per item.

## 5. What no RUSTC replacement covers

| crate | what it is | why a RUSTC replacement does not cover it |
|---|---|---|
| `libsqlite3-sys` (behind `rusqlite`'s `bundled` feature) | the SQLite amalgamation | its `build.rs` drives `cc` over `sqlite3.c`; the Rust side is an FFI shim over `libc` |
| `ring` | the tree's cryptographic primitives — AEAD, hashes, HMAC, entropy | its `build.rs` drives `cc` and per-arch assembly; 24,940 lines of Rust (the census's count) on top of its own C |
| `rustls`, `rustls-webpki`, `webpki-roots` | TLS 1.2/1.3 protocol, certificate verification, the trust store | pure Rust, but they are the TLS *policy*; the primitives stay `ring`. Nothing in std replaces TLS |
| `rusqlite` | SQL over the bundled library | 11,849 lines of Rust bindings whose every boundary is `extern "C"` |
| `libc`, `linux-raw-sys`, `rustix` | the syscall surface | `extern "C"` declarations only — no code to compile, but every `std::os::unix` item blueline uses is a wrapper over these |

The compatibility census records a C compiler in 2 crates — `libsqlite3-sys`, `ring` — and those
are the only units with C in them. It counts `extern "C"` in `find-msvc-tools`, `getrandom`, `libc`, `libsqlite3-sys`, `ring`, `rusqlite` — 1,095 foreign
functions — and that count is a
lower bound rather than a ceiling: `rustix` and `linux-raw-sys` reach the same syscalls through
`macro_rules!`-generated blocks the syntax census does not enter. The tree's TLS is `rustls` +
`rustls-webpki` + `webpki-roots` as policy and `ring` as the primitive implementation — nothing in
std replaces any of it. Two consequences for this project: those units stay exactly as they are
behind a real `cargo` build, and blueline's own `std::os::unix` items (`PermissionsExt`,
`DirBuilderExt`, `CommandExt`, `ExitStatusExt`, `MetadataExt`, `OpenOptionsExt`,
`OsStrExt::as_bytes`, `fs::symlink`) are libc syscall wrappers, so a std implementation cannot be
libc-free either.

## 6. How this was derived, and what it cannot see

Mechanical, four passes per reachable file, no hand-curated list of "what blueline probably uses":
module walk from the crate roots, then literal blanking, then cfg evaluation (facts:
`target_os=linux`, `target_arch=x86_64`, `unix`, `target_env=gnu`, `target_pointer_width=64`,
`debug_assertions`, each crate's recorded feature set; a predicate the evaluator cannot parse keeps
the code, because over-counting is recoverable and a silently dropped `use` is not), then `use`-tree
expansion plus qualified-path matching. Item keys truncate after the first upper-cased segment, so
`std::collections::HashMap::new` is `std::collections::HashMap` and `std::mem::swap` keeps its full
path; a glob import counts as its module. Groups are prefix rules over those keys with a handful of
explicit overrides, and that taxonomy is the page's one soft edge. It never moves a reference count,
but it moves three things a reader should not mistake for measurement: which stage a group ships in
(§4's coverage column), how many items a floor contains, and therefore which items are *candidates*
at that floor. `core::ptr::eq` is a candidate for "cheapest unblocking item" only because `core::ptr`
is filed under `ffi` and ships at stage 6; file it with the functions in `mem/slice/str/num` and that
answer changes. §1's rows and §4's ordering are a judgement built on mechanical counts.

The module walk is measured against rustc itself: the compatibility census records how many `.rs`
files each unit read, and this scan reaches 1,554 of those 1,643 files
(94.6%), matching 117 of 138 crates exactly. The remainder is code the walk
does not model rather than code it rejected: files a build script writes into `OUT_DIR` and a crate
pulls in with `include!(concat!(env!("OUT_DIR"), …))`, and module trees a macro assembles: `rustix`
is the widest gap, 42 files of this walk against 74 rustc read. Nothing in the
missing set is reachable by following `mod` declarations, which is what this tool does.

What it cannot see, in descending order of how much it hides:

- **The prelude.** `Vec`, `String`, `Option`, `Ok`, `?` and every method on them are bare
  identifiers, not paths. Counted by name over the same blanked text below, on an
  "appearance, not resolution" basis (a local variable named `Clone` counts).
- **Method resolution through bounds and deref.** `.map(` is `Iterator::map`, `.len(` is an inherent
  method or `ExactSizeIterator`, and neither is a `std::` path. Same basis, below.
- **Desugaring.** `?` (539 in blueline alone), `for` loops (209), `==`, `+`, indexing and
  `IntoIterator` all demand trait impls the path census cannot name.
- **Macro output.** 9 crates in this tree are `--crate-type proc-macro`
  (`clap_derive`, `displaydoc`, `document-features`, `enumflags2_derive`, `serde_derive`, `thiserror-impl`, `yoke-derive`, `zerofrom-derive`, `zerovec-derive`) and generate std-typed code that exists in no source file. `syn` does not enter a
  macro's token stream either, which is why the language census counts that volume separately.
- **Code this platform never compiles.** Without the cfg pass the same scan yields
  771 items and 9,941 references; with it, 556 and 5,831.
  blueline's own count falls from 883 references to 376. That gap is the
  cross-platform surface the manifests claim and this build never sees, and it is what a grep
  without a cfg pass prices one third too high. 0 packages ship no crate root this walk
  could start from (a `build.rs`-only or root-`lib.rs` layout) and were walked as whole directories
  instead, so their counts keep cfg'd-out files (0 of 138 here).

The dataset is the summary JSON `inventory.py` writes (per-crate, per-item counts) and the two
scripts that produce it sit in `scripts/std_inventory/`, so every number here is re-derived rather
than transcribed: `python3 scripts/std_inventory/inventory.py --check` fails when this page and the
counts it is rendered from disagree.

### The prelude, counted by name (appearances, not resolutions)

| prelude name | occurrences |
|---|---:|
| `Some` | 6,348 |
| `Ok` | 4,813 |
| `Result` | 4,549 |
| `Option` | 4,387 |
| `None` | 3,738 |
| `Err` | 3,341 |
| `Vec` | 2,215 |
| `Clone` | 1,838 |
| `String` | 1,680 |
| `Debug` | 1,618 |
| `Sized` | 1,285 |
| `format` | 1,140 |
| `PartialEq` | 1,081 |
| `Eq` | 1,000 |
| `Copy` | 958 |
| `Box` | 896 |
| `write` | 824 |
| `Default` | 808 |
| `Hash` | 636 |
| `From` | 629 |
| `AsRef` | 512 |
| `assert_eq` | 474 |
| `Iterator` | 471 |
| `debug_assert` | 463 |

### Method names, counted by call site (a lower bound on trait-method surface)

| method | occurrences |
|---|---:|
| `.len(` | 2,596 |
| `.map(` | 1,729 |
| `.iter(` | 1,195 |
| `.push(` | 1,147 |
| `.clone(` | 1,013 |
| `.parse(` | 1,003 |
| `.get(` | 976 |
| `.is_empty(` | 969 |
| `.as_ref(` | 764 |
| `.to_string(` | 701 |
| `.contains(` | 422 |
| `.unwrap_or(` | 390 |
| `.as_str(` | 378 |
| `.starts_with(` | 363 |
| `.into_iter(` | 321 |
| `.collect(` | 317 |
