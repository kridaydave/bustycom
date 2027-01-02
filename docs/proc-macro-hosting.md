# Proc-macro hosting: the bridge, the working derive, and what the host costs

`docs/busty-compiler-architecture.md` §3 says a proc macro is not a parse-phase
concern: it is a dylib linked against the sysroot's `proc_macro`, and expanding one
means speaking rustc's bridge. This page records the decision that work landed on —
the mechanism, the one derive the compiler expands end to end, the hosting choice
with its measured cost, and the refusals that stand where the implementation
stops.

## The decision

A proc-macro crate is a separate compilation unit. `rustc --crate-type proc-macro`
writes a `cdylib` that exports one `#[used] static __rustc_proc_macro_decls_<hash>__`
of type `&[ProcMacro]` — the macros' names, their kinds, and a `Client<I, O>` per
macro — and links its own copy of the `proc_macro` crate, whose client side
serializes every request it makes about token streams, symbols and spans. The
compiler supplies the *server* side through `proc_macro::bridge`. `busty-macro-host`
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
(`compiler/slice/derive/src/lib.rs`, 5565032 bytes); the host that expanded it is built by the same
release, the one `compiler/rust-toolchain.toml` pins, because the bridge is version-locked. Each
stage is a fresh process's peak resident set (`VmHWM`, kB): `empty` is the host binary with nothing
loaded, `load` is it after opening the dylib, scanning its string table for the declarations symbol
and `dlopen`ing it, `expand` and `expand5` are it after one and five expansions, and `process` is a
child host answering one request over its pipe. Medians of 7 runs each; `poopmachine` reports
`noise.level: quiet` and `can_claim_differences: true`, so the wall rows below are claimable deltas
at this host's noise level.

| stage | VmHWM (kB) | VmRSS (kB) |
|---|---:|---:|
| empty | 2996 | 2996 |
| load | 3272 | 3272 |
| expand | 3864 | 3864 |
| expand5 | 3848 | 3848 |
| process (child host, one request) | 3788 | 3788 |

| reading | value | unit | from |
|---|---:|---|---|
| opening and scanning the proc-macro dylib in a compiler-shaped process | 276 | kB | `load` − `empty` |
| one expansion above the loaded and scanned dylib | 592 | kB | `expand` − `load` |
| one expansion in a compiler-shaped process (open, scan, dlopen, expand) | 868 | kB | `expand` − `empty` |
| five expansions above one | ≤ 100 | kB | `expand5` − `expand` |
| opening and scanning a proc-macro dylib (scan + dlopen), wall | 0.389 | ms | `load`, median wall (claimable) |
| one expansion's stage (open, scan, dlopen, one expansion), wall | 0.475 | ms | `expand`, median wall (claimable) |
| a child host's peak, one expansion | 3788 | kB | `process` |

A delta at or below the between-run spread prints as the spread with `≤` (the spread here is 100 kB,
taken from the four in-process stages — `empty`, `load`, `expand`, `expand5` — because they are the
population those deltas are between; the child-process row is one population away and bounds nothing
about them): the host reports `noise.level: quiet`, and a difference smaller than the instrument's
own spread is not a measurement. That is why five expansions above one reads as a bound.

The choice follows the two numbers it is a choice between. **in-process**, one expansion in a
compiler-shaped process adds 868 kB: 276 kB to open and scan the dylib, plus 592 kB for the
expansion itself. That total — the *delta*, not this binary's absolute floor — is what joins the
compiler's peak, and a macro that aborts takes the compiler with it. **process**, the compiler's
rows are untouched and a child host peaks at 3788 kB, with the compiler reading a coded refusal off
the pipe when the child dies. Paying a second process's floor, outside the peak the compiler is
measured by, for a failure that also stays outside it, is the trade this build takes.

<!-- /macro-host-cost -->

The two costs are not the same kind of number. In-process, one expansion adds two things
to a peak the memory budget is written in — the row the design document composes: the
dylib's resident pages and one bounded scan, and then the expansion itself. Both are
charged to the compiler's peak. The in-process row above is this host's reading of that
total; the runner's artifact of the same pin and fixture (`proc-macro-host-cost-<sha>`,
uploaded by the workflow, and the durable reading for that machine) is a reading of the
same two stages on another host, and a `VmHWM` peak is re-measured on the host that
takes it rather than compared across machines, so the split between the loading stage and
the expansion stage is not one number that transfers. Only the five-expansion delta falls
inside this host's spread, and that row is printed as a bound rather than as a saving;
the rest are point measurements the instrument can resolve. The delta, not this host's
floor, is what transfers to the compiler, and a macro that aborts takes the compiler down
with it. A host process keeps the compiler's rows untouched and turns a hard failure into
a coded refusal read off a closed pipe, which is the property the fourth requirement asks
for. That trade is worth a second process's floor here because the peak the programme is
defending is the compiler's own; the host's floor is not in it, and is stated wherever it
applies. What the measurement does not support is a claim that in-process hosting is
cheap: both stages are charged to the compiler's peak.

## What runs end to end

`compiler/slice/derive` is a real proc-macro crate — built by the real rustc, as any
proc-macro crate must be — with one working derive and the failure modes below.
This program compiles, links and runs through `bustc`:

```rust
#[derive(Greeting)]
struct Greeter;
```

`Greeting` reads the struct's name out of the input token stream and returns a `fn
main()` that prints it. The name in the program's output is the evidence: the item
crossed the bridge as tokens, the macro read it, and the compiler compiled what came
back. `tests/proc_macro_derive.rs` builds the dylib with rustc, invokes `bustc` with
rustc's own `--extern name=<dylib>` shape, and runs the executable.

The same fixture carries the literal path, because a literal is where the bridge's
two conventions meet. `Literals` reads every literal in its input and prints their
text, which covers the host-to-macro direction for a string, a byte string, a C
string, a byte, a char and the raw forms; `Quoted` parses one literal of every
quoted form from source text through `proc_macro::Literal::from_str`, which is the
same splice table as `literal_from_str`, and the test compiles and runs a program
that prints what each one produced. The compiler accepts no item shape that carries
a literal *and* compiles — a unit struct with an attribute is refused, by design —
so the input direction is exercised over the host's own pipe and the compiled
direction through `from_str`.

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

A refusal is carried by a marker, not by a panic. `refuse` records the API's name in a
thread-local and answers the caller with a value its own signature already permits — an
empty range, a zero, `None`, the input stream, an identifier interned as `""` — so the
expansion runs to completion on those defaults, and `expand_derive` reads the marker
*before* it reads the result and discards the expansion: the program a macro assembled
from fabricated values is never emitted. It used to panic and let the unwind carry the
message back through the bridge's callbacks, which made a coded `BUSTY002` depend on
the compiler's panic strategy — an aborting binary cannot carry an unwind across those
callbacks, and the refusal degraded into a `BUSTY004 host-exited`. That is why the
compiler's release profile builds with `panic = "abort"`, and why the ICE hook in
`busty-driver` answers rustc's exit 101 rather than a signal. Every default is valid
in this host's own tables — the refused identifier's id is an interned `""`, not an
index the table never handed out — because a second panic at the next lookup would be
a crash where the point is a coded refusal. `cargo test --release` is the lane that
sees the failure this is about: it runs the aborting compiler against the fixture's
`Unicode` derive (an API refused mid-expansion) and its `Completes` derive (a refusal
followed by a complete expansion).

## The failure modes, each a coded refusal

| what happened | code | the diagnostic names |
|---|---|---|
| the macro panicked | `BUSTY004` | the macro, its crate, and the panic's message |
| the macro emitted an error diagnostic | `BUSTY004` | the macro, its crate, and the diagnostic |
| the tokens it returned do not parse as items | `BUSTY004` | the macro, its crate, and the parse error |
| it returned an item this compiler cannot compile | `BUSTY002` | the macro, its crate, and what it produced |
| it called a refused `proc_macro` API | `BUSTY002` | the API, the macro and its crate |
| it printed more lines than the client will skip, or one newline-free blob longer than it will buffer | `BUSTY004` (`host/flooded`) | the macro, its crate, and that the host was killed rather than left with an answer queued |
| no linked crate declares the derive, or two do, or the kind is wrong | `BUSTY002` | the derive and the crates that were searched |
| the dylib is not a proc-macro crate, or the host died | `BUSTY002`/`BUSTY004` | the path, and the host's exit |
| the host binary could not be started | `BUSTY002` | the path and the spawn error |
| the host speaks another release of the protocol, or names none | `BUSTY002` (`host/protocol-mismatch`) | the host's path and both sides' identifiers |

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
- **The pin is the release identifier both ends read, and the measurement.** A dylib
  built by a different rustc generation than the host can abort the host on
  expansion, or expand correctly and misbehave silently — the client entry point
  and the declaration type are not one shape across releases. The dylib itself
  cannot say which compiler built it: rustc's declaration symbol names a crate, not
  a release, so the identifier is on the pipe instead. Every request and every
  answer of the host protocol carries

  `busty-macro-host <version> protocol <n> rustc <release>`

  and each end builds it from *its own* compilation — this crate's version, the
  transport's `PROTOCOL_VERSION` (bumped when a request or an answer changes shape,
  not when the release does), and the release `build.rs` recorded for the rustc that
  compiled that side. Inside one build the two ends link one copy of the crate and
  name one release; across two builds they can agree only if all three values
  agree, which is the point. Two refusals follow from it, and neither is a `dlopen`:

  - the **host** compares a request's identifier with its own in `dispatch`, before
    `ensure_loaded` can open anything, and answers `host/protocol-mismatch` — "this
    host speaks `…` and the compiler that spawned it speaks `…`: the proc-macro
    bridge is one release on both sides, and a dylib is not loaded across the
    difference". A request that names no identifier is refused the same way: a
    client that cannot say which release it is cannot be ordered against this
    loader;
  - the **compiler** refuses an answer from a host whose identifier is not its own,
    or that carries none. This is the direction that matters in a workspace: a
    `target/<profile>/busty-macro-host` left behind by an older `bustc` is found
    beside the compiler and would otherwise answer as if it were this release. The
    diagnostic is the loading side's, `BUSTY002`, naming the host's path and both
    identifiers.

  Because the identifier names the release that built the *host*, a host from
  another generation is refused before it loads anything — and that release is the
  `proc_macro` bridge the dylib was linked against, since the compiler builds the
  dylib with its own pinned toolchain. `ProcMacroCrate::load`'s `# Safety` therefore
  keeps the generation as a caller obligation only for a caller that loads directly,
  as the tests and the measurement do. `scripts/macro_host_cost.py` compares, on
  every `--check` as well as on every
  measurement, the three releases the artifact claims for the bridge —
  `subject.built_by_rustc` for the dylib, `host.host_rustc` for the host, and every
  stage's `rustc` for the binary that served it — against
  `compiler/rust-toolchain.toml`, and refuses an artifact that disagrees with the
  committed pin however consistent it is with itself, and the process stage asks
  the host binary for its identifier (`--version`) rather than keeping a second copy
  of the string that could drift from it. The artifact also records
  `host.ambient_rustc`, the machine's *default* rustc: it built neither side of the
  bridge and no build here uses it, so it is recorded to be distinguished from the
  pin and never compared to it.
- **Derive expansion is bounded by depth and, separately, by a crate-wide total.**
  A derive may return an item that carries a derive, so the pass runs to a fixpoint;
  a chain that keeps producing derives is refused at a depth of 64, and one crate may
  run at most 4096 expansions in total, each refusal a `BUSTY004` naming the macro
  and its crate and saying which bound it reached. The depth is a depth and not a
  budget: a file of a hundred independent derives expands normally, because each of
  those chains is one level deep. A refusal stops the expansion phase, so the errors
  that would follow from compiling the items produced up to it are not printed over
  the cause.
- **The host's stdout is shared with the macros it runs.** A macro's `println!`
  lands on the protocol's pipe, and so does a line it flushes with no newline at
  all. Two frames keep an answer findable: the host writes a record separator
  (RS, `\u{1e}`) immediately before the answer object, so the answer is what
  follows the separator inside a line the macro left half-written, and every
  request carries a `seq` the answer echoes, so a macro's printable output is not
  an answer. Skipping is bounded in both dimensions — by the lines the client will
  skip, and by the bytes it will buffer for one line, because a writer that never
  ends a line never reaches the line count — and either bound is `host/flooded`,
  with the client killing the host rather than leave an answer queued behind the
  text it gave up reading. A macro can still forge an answer if it prints a whole response
  object with the right id behind a separator, which no fixture does and which the
  trust boundary already excludes.
- **The symbol table is one append-only table for the host process's lifetime**,
  not one per expansion: ids are indices into it and are never reused, so two
  expansions in one host never disagree about what an id means. Nothing frees a
  string while the process lives, which is what ident equality by id requires.
- **The artifact records the run that produced it.** An artifact written inside the
  workflow carries a `ci` object naming the pull request's head commit
  (`ci.head_sha`) — the commit the run measured, not the merge commit `GITHUB_SHA`
  names on a pull request — the workflow run (`ci.run_id`) and the repository
  (`ci.repository`); the block above is
  rendered from a reading taken on this device, which was not taken in a run and
  carries no `ci` object, and `--check` accepts both shapes while refusing a `ci`
  object that names only part of its run. The workflow uploads a run's artifact
  only when its measurement step succeeded, so a cancelled or failed run does not
  publish a reading as if it were the run's result.

## A proc-macro crate this compiler builds

Everything above is the rustc-built path. `bustc` now also *builds* a
`--crate-type proc-macro` crate, and what it builds is a real dylib with a real
`proc_macro` crate of its own. Three things had to exist, each of them a wall a
proc-macro crate hit first:

- **`#[proc_macro_derive(Name, attributes(…))]` is a classified attribute.** It is
  accepted on a `pub fn` of a proc-macro build and recorded as a declaration
  (`busty_resolve::Resolution::proc_macro_derives`) — the macro's name, the
  function that expands it, and its helper attributes. The argument text is read by
  one function, `busty_resolve::proc_macro_derive_spec`, so the grammar cannot be
  accepted by the generator and refused by the checker. Outside a
  `--crate-type proc-macro` build it is refused **by name**, because a library that
  exports nothing a loader reads is the silent failure the check exists to prevent;
  `#[proc_macro]` and `#[proc_macro_attribute]` are refused **by kind**.
- **The crate links as a shared object.** Two separate faults, both in the native
  encoder, made every earlier attempt end in `ld: … bad value`. A shared object
  resolves its own definitions to itself (`-Wl,-Bsymbolic` on the link line), and a
  global the object does *not* define — `stderr`, in the panic machinery every crate
  carries — is read through the global offset table
  (`RelocKind::GotPcRel`, `R_X86_64_REX_GOTPCRELX`) rather than PC-relatively.
  `NativeBackend::shared()` is the one switch, set from `Artifact::Shared`, so an
  executable's code is unchanged.
- **The `proc_macro` surface is real and one shape for every crate.** `TokenStream`
  is a `Vec` of `TokenTree` — `from_str` lexes Rust token text (idents and raw
  idents, lifetimes as a joint quote plus an ident, every quoted literal form
  keeping its exact spelling, numbers through radix/fraction/exponent/suffix,
  punctuation with joint spacing, nested groups, both comment forms), the walk
  hands the trees out in order, and `Display` renders text that lexes back to the
  same trees. `Group`, `Ident`, `Literal`, `Punct`, `Span`, `Delimiter` and
  `Spacing` are the rustc surface at their rustc signatures. The splice is not
  flavour-dependent: a proc-macro dylib holds the proc-macro crate and its
  dependencies (`proc-macro2`), and the two exchange `proc_macro::TokenStream`
  values across crate boundaries, so two representations would be two types with
  one name. `is_available()` is a runtime question — the surface calls a flag in
  the runtime every binary and shared object links (`std_runtime.c`), and the
  generated expander sets it around an expansion — so `proc-macro2` takes its
  wrapper path inside the dylib and its fallback outside one, and every bridge
  member still panics outside an expansion as rustc's does (pinned by the
  `conformance/corpus/proc_macro/` cases). The build surface forces the floor
  parts it reaches (`alloc`, `rc`, `text`, `exact_size`, `builders`,
  `scalar_rows`) for that one crate type, and the surface is shared (`Rc`) because
  this build clones no `Vec<T>`.

What a loader gets. The compiler embeds a declaration table in the artifact — a
marker line, one line per macro (`name|kind|helper,helper`), an end line — generated
from the declarations above and kept live by a `pub fn __busty_proc_macro_decls` the
crate never calls (`busty_driver::prelude::PROC_MACRO_DECLS_MARKER`, `…_END`).
`busty_macro_host::bustc_declarations` reads that table out of the file's bytes, and
`ProcMacroCrate::load` prefers it over rustc's `__rustc_proc_macro_decls_*` symbol —
a `bustc` dylib exports no such symbol and could not, because the bridge is rustc's
own client ABI. So a `bustc`-built dylib loads, and `macros()` lists its derives with
their helper attributes.

**Expansion runs through three entry points the compiler generates into the dylib.**
The table says what the crate declares; a loader also has to be able to ask for an
expansion, and rustc's channel for that — a declaration symbol whose entries speak
the bridge's client ABI — is the one thing a `bustc` dylib cannot carry. So the
registration writes three `pub fn`s, each exported under its own name rather than
under this crate's mangling (`crate::prelude::PROC_MACRO_{PUT,EXPAND,ANSWER}_SYMBOL`,
and a test holds the two spellings equal):

| symbol | signature | what it does |
|---|---|---|
| `busty_proc_macro_put_v1` | `fn(usize, usize) -> usize` | store one byte of the pending request at an index — the derive's name first, then the item's tokens |
| `busty_proc_macro_expand_v1` | `fn(usize, usize) -> usize` | expand the derive named by the request's first `usize` bytes over the `usize` bytes after it; answer the length of the output token text, or a sentinel |
| `busty_proc_macro_answer_v1` | `fn(usize) -> usize` | the byte at an index of that output, `0` past its end |

Every argument is a `usize`, because `extern "C"` functions are refused by this
build: the ABI is this compiler's own, scalar-only by construction, and documented
here rather than inherited from a header. Bytes cross one call at a time in both
directions instead of as a pointer, so every buffer stays on one allocator's side of
the boundary — the request and answer buffers are two `static mut` arrays inside the
dylib (65,535 bytes each: one less than the largest array this backend gives a
layout, and `from_raw_parts` is not needed on this path at all). A dispatcher at the
crate root reads the name, calls a `pub` wrapper generated into that derive's own
module — a `#[proc_macro_derive]` function is private as often as not — and stows the
answer with `Display`, which is the same text a client would send back over the
bridge.

Three answers are not a length: `usize::MAX` the table and the dylib disagree about
the name (`host/no-such-macro`), `usize::MAX - 1` the item's tokens do not lex
(`host/bad-input`), and `usize::MAX - 2` the expansion is longer than the buffer this
build carries (`host/answer-too-large`). A request longer than the buffer is the same
refusal from the writing side. An artifact that carries the table and no expander was
built before this landing: `host/bustc-abi` names the missing symbol and says only a
rebuild gives one.

**What the four failure modes do on this path.** A derive that panics, or returns
tokens that do not parse, or returns an item this compiler cannot compile, reaches the
same coded refusals the bridge path does: `BUSTY004` with `host/host-exited` when the
panic aborts the host process, `BUSTY004` naming the derive and crate when the tokens
are not items, `BUSTY002` when the item is one the compiler cannot lower. The panic is
the interesting one: the dylib carries this compiler's own panic machinery, which
aborts rather than unwinds — so nothing on either side can catch it, and the process
transport is the whole protection. In process mode the compiler reads
`host/host-exited`; a caller that loads such a dylib in-process (the tests and the
measurement do) dies with it. `compiler/crates/busty-driver/tests/proc_macro_crate.rs`
pins the expansion end to end, the loader's own view of it, and the two symbol
tables' agreement; the corpus case `proc_macro/derive_crate_dependency` is the whole
path with no artifact built by hand — cargo compiles the dependency through `RUSTC`,
this compiler expands it, and the program prints the name its derive read off the
item's own tokens.

## What the next thread builds on

- **The host is the seam.** `busty-macro-host` is a library (load, register, expand)
  and a binary (a line protocol, one request per line). A new capability is a method
  on the server trait, not a new transport.
- **Spans are the first gap.** Everything a `derive` needs today works without them;
  a macro that reports a location, or a diagnostic that points inside expanded code,
  needs the expansion's source text and will have to be given it explicitly. The
  refusal names the method so the gap is visible in a build, not in a bug report.
- **`proc_macro` is unstable.** The server side is `#[feature(proc_macro_internals)]`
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
- **Cargo builds the dylib with `bustc`, and expands it.** `-C prefer-dynamic` and
  the bare `--extern proc_macro` are read, so a dependency declared `proc-macro =
  true` compiles through `RUSTC` like any other crate, and the artifact it produces
  is then handed back as `--extern name=<dylib>` for the consumer — the case
  `proc_macro/derive_crate_dependency` is the whole path. The rig builds
  `busty-macro-host` beside the compiler when it is missing rather than reading its
  absence as a compiler refusal, because the gate's build step produces `bustc` alone.
- **Two things this path does not do yet.** An attribute or function-like macro is
  still refused by kind at its declaration, and an expansion is bounded by the
  65,535-byte answer buffer rather than by any statement about what a macro may
  produce. A derive that needs a span's source text still meets the same refusals the
  bridge path has.
