# The conformance corpus

Does busty produce the same program as rustc, on the same source? Every case in
`corpus/` asks that, and `../scripts/conformance.py` answers it by building the
case twice — once with the system `rustc`, once with `bustc` behind `RUSTC=` — and
running both executables.

Adding a case is adding a file (or a directory) and nothing else: the floor is a
minimum, so growing the corpus never edits `floor.json`, and two branches that each
add a case touch no line in common. `scoreboard.json` and the block in `../README.md`
are written by the push job on master (the `derive` job of `.github/workflows/busty.yml`), which
measures master, raises the rungs to what it measured and commits all three files
together — a branch that regenerates them is the conflict this arrangement removes,
and `scripts/check_derived.py` fails a branch that touches them.
`corpus/<category>/<name>.rs` is one crate source with a header of `// key = value`
lines above a `// ---` line:

```rust
// kind = "pass"
// stdout = "hello\n"
// exit = 0
// ---
fn main() { println!("hello"); }
```

The directory is the category (`slice`, `items`, `macros`, `expr`, `crate`,
`errors`, `arrays`), the file name is the case name, and the header is the whole contract.

## A case is one file, or a directory of files

A crate with modules is a directory: `corpus/<category>/<name>/`, whose root source
is `main.rs` — that file holds the header, and its source is what sits below the
`// ---` line — and whose other `.rs` files are the modules the root reaches:

```
corpus/crate/mod_file/
├── main.rs        the header, then `mod shapes; fn main() { … }`
└── shapes.rs      the module `main.rs` declares
```

The files are staged into `src/` at the paths they have in the case directory, so
`main.rs` becomes `src/main.rs` and `shapes/point.rs` becomes `src/shapes/point.rs`.
Every other `.rs` file must be reachable from `main.rs` through a `mod name;`
declaration, resolved as `name.rs` or `name/mod.rs` in the module directory of the
file that declares it — the declaring file's own directory for `mod.rs`, a directory
named after its stem for any other file, and one more directory level for every
inline `mod name { … }` above the declaration. An unreachable file is an error,
because neither compiler would compile it and the case would count a file it never
read. A case directory holds `.rs` files and the directories its modules live in, and
nothing else. One directory is one case, whatever it holds.

Nothing under `corpus/` is invisible. A `.rs` file anywhere but
`corpus/<category>/<name>.rs` or inside `corpus/<category>/<name>/` — at the root, or
one directory too deep — is an error, and so is any other file in the tree except a
`README.md` at `corpus/` or at a category directory: a case saved as `case.rs.bak` or
a stray note is a corpus whose contents are only partly counted. A case directory is
stricter still — it holds the `.rs` files of one crate and the directories its
modules live in, and nothing else, not even a `README.md`. An unknown key, a key declared twice, a key the
`kind` cannot use, and a quoted value that is not a JSON string are errors too.

| key | required | what it is |
|---|---|---|
| `kind` | yes | `pass`, `refuse`, or `error` |
| `stdout` | `pass`, `refuse` | the exact bytes rustc's binary writes, JSON-escaped |
| `exit` | `pass`, `refuse` | the status rustc's binary returns: a non-negative exit code, or the negative number a run reports for a signal (`-6` for `SIGABRT`, which a panic inside a destructor during unwinding produces) |
| `code` | `refuse`, `error` | the diagnostic code busty must emit: `BUSTY002` for a `refuse`, or the code rustc emits (`E0601`, …) for an `error` |
| `rustc_code` | no | `error` only: the code rustc must emit, when it differs from `code` |
| `notes` | no | a sentence for the reader; never read by the rig |

Every value but `exit` is a quoted JSON string — a bare token is an error, not a
second looser syntax — and `exit` is a bare integer. A quoted value has to be
UTF-8-encodable: `"\uD800"` is legal JSON and not a string any program can print.
That also bounds what a case can demand: a program whose output is not valid UTF-8
(`std::io::stdout().write_all(&[0xff])`) has no `stdout` a header can hold, and such
a case reads `corpus-invalid` with the bytes named — the format cannot express it yet.

Every case is built as `edition = "2024"`, in the dev profile, with no other flags.
The corpus cannot say otherwise yet: an `edition` key is not in the format, and the
edition a case's recorded stdout and exit were taken under is part of the contract
rather than a detail. When a case needs another edition, that is a new key and a new
line here, not an override buried in the runner.

## What the closure layer does not do, and why the corpus says so

A `Fn`/`FnMut`/`FnOnce` bound is checked against the closure's own kind and
signature at the instantiation the call site names; there is no `dyn`, no
`Box<dyn Fn>`, no iterator adapter and no `async`, and a user `impl Fn for …` is a
different surface. None of those is exercised here. The divergences that *are* named:

- **Closure parameter types must be annotated, or come from the expected signature.**
  `let f = |x| x + 1; f(1)` compiles under rustc, which infers `x` from the call;
  this build refuses it with `E0282` rather than guessing a parameter type from a
  call that may not exist yet. No case leaves a closure's parameter type to its call
  sites.
- **A closure is not coerced at a join.** `let f = if b { |x: i64| x + 1 } else { |x: i64| x + 2 };`
  compiles under rustc, which coerces both arms to `fn(i64) -> i64`; this build joins
  the arms with no expected type and refuses with `E0308`. Annotating the binding
  (`let f: fn(i64) -> i64 = if b { … } else { … };`) works, and no case leaves a
  closure at the join of an `if` or a `match`.
- **A call's callee must be a path.** `f(1)` is a call of a binding; `(f)(1)` and
  `(|x: i64| x + 1)(1)` are `BUSTY002`, because the syntax layer reads a call's
  callee from a path rather than from any expression. This is the pre-existing
  grammar, not something the closure layer narrows.
- **A parameter's `Copy`-ness comes from the instantiation.** A generic body is
  checked as the concrete program it becomes, so `fn call<F: FnOnce()>(f: F) { let h =
  f; h(); h(); }` compiles here — the closure passed in is `Copy` — where rustc
  refuses: `F` is moved by the first use, whatever the instantiation copies. A call
  *through* the parameter is exact (its kind comes from the bound), and a move of the
  parameter into another binding or into a capture is not tracked. The same is true of
  a plain generic value at master (`fn take<T>(x: T) { let y = x; }`), so no case
  depends on either form.
- **Capture is per variable, not per place.** rustc captures `p.x` alone; this build
  captures the whole `p`. A program that uses one field through a closure and
  another field directly is fine in both, but a program whose borrow checker result
  depends on the narrower capture is not in the corpus.
- **A capture is not borrow-checked.** The checker refuses a write through a
  captured variable that is not `mut`, and a moved value read twice, but it does not
  reason about the *lifetime* of a capture: two closures mutably capturing one
  variable compile here where rustc says `E0499`, and a write to a variable a closure
  borrowed compiles where rustc says `E0506`. The non-closure forms of both are
  already accepted at master, so this is the borrow checker's existing reach rather
  than something the closure layer removed; no case depends on it either way.
- **A closure inside a closure may not capture at all** (`BUSTY002`,
  `corpus/expr/closure_nested_capture.rs`): the name lives in the parent's
  environment — whether it is the parent's capture, its parameter, or its own local —
  and this build has no place to put a reference into another environment. A closure
  inside a closure that captures nothing of the parent's is ordinary and passes.
- **A generic function used as a value is refused** (`BUSTY002`): one address cannot
  stand for every instantiation, and the value has no type arguments to say which.

## The three kinds

- **`pass`** — busty must reproduce rustc's observable behaviour: the same stdout,
  byte for byte, and the same status — an exit code, or the signal a binary dies of,
  which a run reports as a negative number. A refusal under `BUSTY002` — the code that
  means the surface is not implemented yet — is a `refused`, not a `failed`: a case
  not asked is a result rather than a bug, and the floor's `min_passed` is what
  notices when a case that used to pass stops passing. A refusal under any other
  code is a `failed` (`wrong-code`), because every other code says the compiler broke
  on a program it must compile — `BUSTY001` is an internal invariant, and counting it
  as a result would let a compiler bug read as coverage. Anything else — a different
  program, a crash, a build that stops with no code — is a `failed` too.
- **`refuse`** — the angle rustc accepts and busty does not implement yet. busty
  must stop with the coded diagnostic in `code` and emit nothing. That is a
  `refused`: a result, not a failure, and never counted as a pass. Every refusal
  the corpus asks for today is `BUSTY002`, so that is what every `refuse` case
  declares; the `code` is pinned per case so that the first refusal with a
  code of its own is a change the corpus has to be told about, not one it absorbs.
- **`error`** — the program is invalid and rustc rejects it with `rustc_code`
  (`code` when not written). busty must reject it with `code`. A refusal that agrees
  with rustc is a conformance pass — the one place a refusal can be one, because the
  case asks for a refusal. A case that has to record two different codes is a
  `failed` row reading `code-divergence`: both compilers refuse the program, and the
  diagnostic surface is not conformant yet.

## The three verdicts

| verdict | meaning |
|---|---|
| `passed` | the two compilers agreed, byte for byte, or agreed on the invalid program and its code |
| `refused` | busty stopped with a coded diagnostic and emitted nothing, so nothing was claimed |
| `failed` | a miscompile, a crash, a wrong output, or a refusal a build system cannot read |

Every `failed` carries a `reason`:

| reason | whose defect it is |
|---|---|
| `mismatch`, `wrong-code`, `silent-accept`, `code-divergence` | the compiler's |
| `nocode` | the compiler's — it stopped with no diagnostic a build system can read; on the *reference* side it is the host's, and `--write` refuses a run whose reference never produced a result |
| `no-code` | the compiler's — its diagnostic is coded but the code is neither `BUSTY###` nor `E####`, so a build system can read the code but not trust it |
| `corpus-invalid` | the case's: rustc did not do what the header says |
| `timeout`, `unavailable`, `unrunnable` | neither: the build or the program did not finish, or cargo was not there |

`corpus-invalid` is checked on every run, so the corpus cannot quietly record a wrong
expectation, and the gate refuses to treat a `--write` as the fix for it.

## The floor

`floor.json` is the gate, and both rungs are **minima**. `min_cases` stops the
corpus shrinking: deleting a case is not a way to pass, and the count falling below
the rung is the commit that says so. `min_passed` fails on the commit that breaks a
pass. Neither is an equal count, because a rung that has to be moved up in every
commit that grows the corpus is a line two branches both write, and the merge they
then have to resolve by hand is this repository's most reliable source of
conflicts. The slack a minimum allows is not silent: the run publishes it
(`gate.slack` in the artifact, and the block above states how far the run sits above
each rung), and the scheduled writer raises both rungs to what master measured and
is held to leaving none of it behind. A rung that *falls* is a deliberate corpus
decision and appears in a pull request's diff as exactly that. `failed_exempt` names each known defect by case *and* reason, so a
different failure of the same file still fails, and an exemption that stops failing
— or starts failing for another reason — fails the gate until it is retired. A
`refuse` case the compiler has outgrown is the same kind of debt: the scoreboard
marks it `promote`, and the gate fails until the case is flipped to `pass` — the
promotion is the branch's, the rung is the writer's. `refused_exempt` is the mirror image of
that budget: a case the corpus declares `pass` that this build refuses lands in the
refused tally, which no floor counts, so without a rule it would be born dead and
the gate would stay green. Each entry names the case, the code and the phrase it refuses with,
and the surface it waits on, and the gate compares the code and the phrase against
what the run produced, so a different refusal of an exempted case fails too; an
entry whose case starts passing is stale and fails the gate.

## Running it

```
./scripts/conformance.py --check          # the page re-derives from the artifact (default)
./scripts/conformance.py --mutate         # ... and every integer the block publishes is gated  (CI)
./scripts/conformance.py --gate           # run, then enforce floor.json                          (CI)
./scripts/conformance.py --write --as-writer   # the scheduled writer only
```

`--write` is the scheduled writer's: it runs the corpus, writes
`scoreboard.json`, raises `floor.json`'s rungs to what it measured and re-renders the
block, in one commit (the `derive` job of `.github/workflows/busty.yml`). Without `--as-writer`
it exits 2 before measuring anything and names the writer, because a branch that
regenerates these files is exactly the copy of a number that two branches then
conflict over. A branch adds its case and states no count.

`--gate` on a branch does not read the files in its tree at all: it takes the floor
and the scoreboard out of `origin/master` (`git show`, or `--master-ref` for another
revision) and holds this head to what that record claims, row by row — a case master
passes must still pass, a case master refuses must still be refused, no case may
vanish, and the totals may not fall below master's rungs. So a branch is judged on
master's guarantees however far behind master it is, and it never has to re-derive a
number to go green. When master lands something new, the next rebase is a text merge
of the branch's own lines; the artifacts are not in it.

A case's build gets `CONFORMANCE_BUILD_TIMEOUT_S` seconds (default 180) and its run
`CONFORMANCE_RUN_TIMEOUT_S` (default 20). A reference that times out is a host failure,
not a case failure, so `--write` refuses to record it: raise the limit for a case that
is genuinely slower than the default.

Exit 0 when the check passes and, with `--gate`, the floor is met; 2 on any
disagreement between the page and the artifact, an unmet floor, a `--write` without
`--as-writer`, or a case file that does not parse; 4 when the committed scoreboard is
missing or empty, so a caller can tell a missing artifact from a failed gate.

`--gate` has two modes. As a branch (`--gate`) it enforces the floor and the
exemptions, requires the *committed* scoreboard to be internally consistent and to
render the block the page publishes, and reports — without failing — how far the
branch's run is from the committed record (`stale`), because that record is a
measurement of master and the writer refreshes it hourly. As the writer
(`--gate --as-writer`) it requires the committed scoreboard to be *this* run, row by
row, and the floor to carry no slack.

`--run` is a recording of the corpus, not a verdict: it exits 0 whenever the run finished,
even with a `failed` row in it, and 2 only when a case file does not parse or the compiler
is missing.

`--write` records the same run in the artifact and the block. It proves the new page
re-derives first, so a page that would not check leaves both files untouched (exit 2). With
the page proved, it writes both and exits 0 when the floor is met, 2 when it is not — the
artifact still records a red corpus, because that is a fact to keep and the exit says so.

A caller that wants a red corpus to be a red exit code runs `--gate`.
