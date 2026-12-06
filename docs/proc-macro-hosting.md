# Proc-macro hosting: the bridge, the working derive, and what the host costs

`docs/busty-compiler-architecture.md` §3 says a proc macro is not a parse-phase
concern: it is a dylib linked against the sysroot's `proc_macro`, and expanding one
means speaking rustc's bridge. This page records the decision that work landed on —
the mechanism, the one derive the compiler expands end to end, the hosting choice
with its number, and the refusals that stand where the implementation stops.

## The decision

A proc-macro crate is a separate compilation unit. `rustc --crate-type proc-macro`
writes a `cdylib` that exports one `#[used] static __rustc_proc_macro_decls_<hash>__`
of type `&[ProcMacro]` — the macros' names, their kinds, and a `Client<I, O>` per
macro — and links its own copy of the `proc_macro` crate, whose client half
serializes every request it makes about token streams, symbols and spans. The
compiler supplies the *server* half through `proc_macro::bridge`. `busty-macro-host`
is that server: it opens the dylib, reads the declarations symbol, and answers one
expansion through the real client. Nothing about the ABI is invented here, which is
the point — a hand-rolled stand-in would pass its own tests and fail on the first
real crate.

**The host is a process, and the compiler spawns it.** The alternative — `dlopen`
into the compiler — is rustc's own route and was measured beside it. The numbers,
the basis and the reasoning are in the block below, rendered from
`compiler/slice/macro-host-cost.json` by `./scripts/macro_host_cost.py`, which also
gates every number in it.

<!-- macro-host-cost (rendered from compiler/slice/macro-host-cost.json by scripts/macro_host_cost.py) -->
### Hosting cost, measured on `poopmachine`

One `#[derive(Greeting)]` expansion of a proc-macro dylib built by rustc 1.96.1
(`compiler/slice/derive/src/lib.rs`, 5430992 bytes). Each row is a fresh process's peak resident set
(`VmHWM`, kB): `empty` is the host binary with nothing loaded, `load` is it after `dlopen`ing the
dylib, `expand` and `expand5` are it after one and five expansions, and `process` is a child host
answering one request over its pipe. Medians of 7 runs each; `poopmachine` reports `noise.level:
busy` and `can_claim_differences: false`, so these are resident-byte readings, not wall-time claims.

| stage | VmHWM (kB) | VmRSS (kB) |
|---|---:|---:|
| empty | 2976 | 2976 |
| load | 8552 | 3132 |
| expand | 8520 | 3612 |
| expand5 | 8540 | 3644 |
| process (child host, one request) | 8680 | 3676 |

| reading | value | unit | from |
|---|---:|---|---|
| loading the dylib into a compiler-shaped process | 5576 | kB | `load` − `empty` |
| one expansion above the loaded dylib | ≤ 364 | kB | `expand` − `load` |
| five expansions above one | ≤ 364 | kB | `expand5` − `expand` |
| one `dlopen`, wall | 5 | ms | `load`, median wall (not claimable) |
| one expansion, wall | 7 | ms | `expand`, median wall (not claimable) |
| a child host's peak, one expansion | 8680 | kB | `process` |

A delta at or below the between-run spread prints as the spread with `≤` (the spread here is 364 kB,
taken from the four in-process stages — `empty`, `load`, `expand`, `expand5` — because they are the
population those deltas are between; the child-process row is one population away and bounds nothing
about them): the host reports `noise.level: busy`, and a difference smaller than the instrument's
own spread is not a measurement. That is why the expansion rows read as a bound and the loading row
does not.

The choice follows the two numbers it is a choice between: **in-process**, loading the dylib into a
compiler-shaped process adds 5576 kB — the *delta* is what transfers to the compiler's peak, not
this binary's absolute floor — and a macro that aborts takes the compiler with it; **process**, the
compiler's rows are untouched and a child peaks at 8680 kB, with a compiler that reads a coded
refusal off the pipe when the child dies. That is the trade this build takes.

<!-- /macro-host-cost -->

The two costs are not the same kind of number. In-process, the dylib's pages join a
peak the memory budget is written in — the row the design document composes — and a
macro that aborts takes the compiler down with it. A host process keeps the
compiler's rows untouched and turns a hard failure into a coded refusal read off a
closed pipe, which is the property the fourth requirement asks for. That trade is worth a
second process's floor here because the peak the programme is defending is the
compiler's own; the host's floor is not in it, and is stated wherever it applies.

## What runs end to end

`compiler/slice/derive` is a real proc-macro crate — built by the real rustc, as any
proc-macro crate must be — with one working derive and the failure modes below.
This program compiles, links and runs through `bustyc`:

```rust
#[derive(Greeting)]
struct Greeter;
```

`Greeting` reads the struct's name out of the input token stream and returns a `fn
main()` that prints it. The name in the program's output is the evidence: the item
crossed the bridge as tokens, the macro read it, and the compiler compiled what came
back. `tests/proc_macro_derive.rs` builds the dylib with rustc, invokes `bustyc` with
rustc's own `--extern name=<dylib>` shape, and runs the executable.

`#[derive(Default)]` would not have been a smaller honest step. `Default` expands to
an `impl Default for … { fn default() -> Self { … } }`, and this front end has neither
an `impl` item, nor struct construction, nor a return type in a body — so a standard
derive would have been refused at the item gate after expanding correctly. The
custom derive proves the same mechanism (a dylib built by rustc, loaded, registered,
expanded, parsed, compiled) while emitting only the one item shape this compiler
lowers. It is the smallest honest demonstration, and it is stated as such.

## The surface, implemented and refused

The bridge's server trait is the whole `proc_macro` API. What is implemented is what
the derive path needs; everything else is refused **by name**, which turns into a
coded diagnostic naming the macro and its crate rather than a crash or a default:

| method group | status |
|---|---|
| token streams: `ts_from_str`, `ts_to_string`, `ts_clone`, `ts_drop`, `ts_is_empty`, `ts_from_token_tree`, `ts_concat_trees`, `ts_concat_streams`, `ts_into_trees` | implemented over `proc_macro2` token trees, so punctuation spacing, delimiters and literal kinds survive the round trip |
| symbols: `intern_symbol`, `with_symbol_string` | implemented over one append-only id table per host process: an identifier is interned once and its id (a plain index into that table) is never reused or freed, because ident equality is by id |
| `literal_from_str` | implemented; the text is validated by the real lexer before it is split into the bridge's kind/value/suffix parts |
| spans: `span_debug`, `span_start`, `span_end`, `span_source`, `span_resolved_at`, `span_save_span`, `span_recover_proc_macro_span` | implemented as opaque ids — the host has no source map, and the token text is what the compiler consumes |
| spans: `span_byte_range`, `span_line`, `span_column`, `span_file`, `span_local_file`, `span_join`, `span_subspan`, `span_source_text` | **refused by name**: they need the expansion's source text, which a host that never read the file does not have |
| `ts_expand_expr` (macro expansion from inside a macro) | **refused by name** |
| `symbol_normalize_and_validate_ident` (non-ASCII identifiers) | **refused by name** |
| `injected_env_var` | implemented; `track_env_var`/`track_path` are no-ops because this compiler keeps no incremental state |
| `emit_diagnostic` | collected; an error-level diagnostic fails the expansion |

Attribute macros and function-like proc macros are recognised and refused by kind:
the compiler has no surface for them yet, and a derive request for one says so. Build
scripts and a full `proc_macro` API are out of scope, as the brief says.

## The failure modes, each a coded refusal

| what happened | code | the diagnostic names |
|---|---|---|
| the macro panicked | `BUSTY004` | the macro, its crate, and the panic's message |
| the macro emitted an error diagnostic | `BUSTY004` | the macro, its crate, and the diagnostic |
| the tokens it returned do not parse as items | `BUSTY004` | the macro, its crate, and the parse error |
| it returned an item this compiler cannot compile | `BUSTY002` | the macro, its crate, and what it produced |
| it called a refused `proc_macro` API | `BUSTY002` | the API, the macro and its crate |
| no linked crate declares the derive, or two do, or the kind is wrong | `BUSTY002` | the derive and the crates that were searched |
| the dylib is not a proc-macro crate, or the host died | `BUSTY002`/`BUSTY004` | the path, and the host's exit |

Two codes, because the two failures are different facts: `BUSTY004` is the macro
failing, `BUSTY002` is this compiler not implementing what it was asked. Both are
errors with a `code.code`, so cargo classifies on them rather than on prose.

## Limits

- **There is no per-expansion timeout.** A macro that loops forever hangs the
  compiler that invoked it, which is what rustc does and what this host does
  deliberately: the process transport isolates a macro that *fails*, not one that
  runs too long. The stderr pipe is `/dev/null` for the same reason it must not be
  left unread — a macro that prints a hundred thousand lines expands normally
  instead of blocking on a full pipe nobody drains.
- **The pin is enforced by the measurement and not by the compiler.** A dylib
  built by a different rustc generation than the host can abort the host on
  expansion, or expand correctly and misbehave silently — the client entry point
  and the declaration type are not one shape across releases. `ProcMacroCrate::load`'s `# Safety` states
  that the caller owns that precondition, because nothing on the compiler's path
  verifies it — the dylib's protocol carries no release to read. So
  `scripts/macro_host_cost.py` refuses any artifact whose host or fixture was
  built by anything but `compiler/rust-toolchain.toml`'s release, and the
  compiler takes the dylib it is handed.
- **The host's stdout is shared with the macros it runs.** A macro's `println!`
  lands on the protocol's pipe, so every request carries a `seq` the answer
  echoes, and the client skips lines that are not the answer to its own request
  (bounded, so a macro that never stops printing is a coded refusal rather than a
  hang). A macro cannot corrupt the protocol by printing; it can still forge an
  answer if it prints a whole response object with the right id, which no fixture
  does and which the trust boundary already excludes.
- **The symbol table is one append-only table for the host process's lifetime**,
  not one per expansion: ids are indices into it and are never reused, so two
  expansions in one host never disagree about what an id means. Nothing frees a
  string while the process lives, which is what ident equality by id requires.

## What the next thread builds on

- **The host is the seam.** `busty-macro-host` is a library (load, register, expand)
  and a binary (a line protocol, one request per line). A new capability is a method
  on the server trait, not a new transport.
- **Spans are the first gap.** Everything a `derive` needs today works without them;
  a macro that reports a location, or a diagnostic that points inside expanded code,
  needs the expansion's source text and will have to be given it explicitly. The
  refusal names the method so the gap is visible in a build, not in a bug report.
- **`proc_macro` is unstable.** The server half is `#[feature(proc_macro_internals)]`
  and the crate is built with `RUSTC_BOOTSTRAP=busty_macro_host`, scoped to this one
  crate in `compiler/.cargo/config.toml` — every other crate in the workspace is
  still the stable channel, and `#![feature]` elsewhere is still E0554. The bridge's
  ABI is locked to one rustc generation: the client's entry point and the macro
  declaration type are not the same shape in later releases, so
  `compiler/rust-toolchain.toml` pins the release this host speaks instead of
  following `stable`, and `scripts/macro_host_cost.py` refuses to record a
  measurement whose host was built by anything else. A toolchain bump is a code
  change here, and the release the measurement was taken on is printed either way.
- **A derive's input is the item without its `#[derive]` attribute**, which is what
  rustc passes and what `busty-syntax` hands over. A macro that expects to see its
  own attribute will not.
- **The consumer fixture is `compiler/slice/derive`.** Adding a derive means adding a
  `#[proc_macro_derive]` there and a case in `tests/proc_macro_derive.rs`; the
  compiler itself does not change.
- **Cargo cannot build the dylib with `bustyc` yet.** A proc-macro crate compiles
  with rustc, and this build invokes the consumer with rustc's `--extern
  name=<dylib>` shape. A `cargo build` whose dependency *is* a proc-macro crate is the
  next thing the transition needs, and it is the proc-macro compilation path, not the
  host.
