# What a coded refusal means, and which actor it names

A build system reads two things from this compiler: the `code.code` of the first
error diagnostic, and the exit status. Both have to name the same actor, because a
caller acts on them differently:

| actor | what a caller should do | code | `bustc` exit |
|---|---|---|---|
| the machine | fix the host, retry the same crate | `BUSTY006` | 2 |
| this compiler lacks a surface | stop asking this compiler; use another, or wait | `BUSTY002` | 1 |
| this compiler has a defect | file a bug here; do not rewrite the crate | `BUSTY001` | 1 |
| the program is invalid | show the diagnostic; do not retry as-is | rustc's `E0xxx`, or `BUSTY003` | 1 |
| a proc macro failed | the macro's error, or this build's macro support | `BUSTY004` | 1 |
| an instantiation never ends | rustc reports it uncoded; this build names it | `BUSTY005` | 1 |

Before `BUSTY006` existed, six sites answered `BUSTY002` to a full disk, a
read-only output directory and a host with no linker. A build system reading
`BUSTY002` concludes "this construct is not implemented" and goes looking for a
different compiler — over a failing disk. That is the bug this document closes:
the code and the exit status now say *the machine*, and nothing about the crate.

## `bustc`'s exit status

| status | meaning |
|---|---|
| 0 | the build finished |
| 1 | the program was refused, or the invocation was bad (rustc's own status for both) |
| 2 | the invocation could not be served at all: **a host failure**. No verdict about any program exists |
| 101 | an internal error (rustc's ICE status; a panic answers this) |

Exit 2 is not a fourth behaviour invented here. It is `Status::Unusable`, which
already answered a compile thread that could not be spawned (`main.rs`) and a
doctest scratch directory that could not be created (`doctest.rs`); both are the
same statement as a full disk: *the build did not run*. rustc's contract for 0, 1
and 101 is untouched, and cargo treats 2 as a failed build with the diagnostic on
stderr, as it does 1. `--error-format=json` carries `"code":{"code":"BUSTY006"}`
on the same diagnostic, so a caller that classifies on codes never has to read the
status at all.

**Why not 3 or 4?** The status set is rustc's, and a "drop-in `RUSTC=`" that
invented a fourth status for a class rustc has no status for would be a status no
build system knows how to read. The status that says "no verdict about the
program" already existed and was already used for exactly this.

## The measurement harness keeps its own contract

`./busty run` is a different binary with a different contract, and it does not
change here: **0** when the plan finished (individual case failures are recorded,
not fatal), **3** when the wall budget ran out, **2** on bad input or a plan
problem with `{"error": …}` on stdout, **130** on interrupt. No host-failure exit
is added, because the harness's status is about the *plan*, not about any case's
compiler:

- a case whose command failed — a `bustc` exit 2 included — is a `failed` row in
  the run directory, and the plan still finished, so the run still exits 0 or 3;
- a plan the harness cannot serve at all (a bad plan file) is exit 2 already,
  with `{"error": …}`, and that is the arm a host failure that stops the *plan*
  would take rather than a new number.

The compiler's 2 and the harness's 2 are therefore two contracts that happen to
share a number. They are not the same claim: one says a compile was not served,
the other says a run plan was not served.

## The conformance gate

`scripts/conformance.py` reads cargo's `--message-format=json`, classifies on
`code.code`, and gives `BUSTY006` its own status, `host-failure`:

- the row's verdict is `failed` with reason `host-failure`, so the gate fails;
- `host_failures()` names the row in the problems list, so `--gate`, a shard and
  `--write` all refuse — a run that measured the host must not write the corpus;
- the "not one program ran" heuristic counts `host-failure` beside `refused` and
  `nocode`, so a host with no linker still reads as a host with no linker.

A host failure can never be recorded as `passed` or `refused`, which is what keeps
it out of `conformance/scoreboard.json` and off the rungs of `floor.json`.

## Every site that answers from a failed operation

The census below is every place the compiler reported a failed filesystem or
process operation, with the actor it named before this change and after. Sites
that already named the right actor (`E0583` for a `mod` with no file) are listed
so the table is a census rather than a diff.

### The machine — now `BUSTY006`, exit 2

| where | the operation | before | after |
|---|---|---|---|
| `pipeline.rs`, `--out-dir` | `create_dir_all` | `BUSTY002` "could not create" | `BUSTY006` |
| `pipeline.rs`, metadata | `fs::write` of `lib*.rmeta` | `BUSTY002` "could not write" | `BUSTY006` |
| `pipeline.rs`, dep-info | `fs::write` of `*.d` | `BUSTY002` "could not write" | `BUSTY006` |
| `pipeline.rs`, `write_object` | `fs::write` of one object | `BUSTY002` "could not write" | `BUSTY006` |
| `pipeline.rs`, `runtime_object` | scratch dir for the C runtime object | `BUSTY002` "could not create/write" | `BUSTY006` |
| `pipeline.rs`, `record_object` | streaming pack create/append | `BUSTY002` | `BUSTY006` |
| `pipeline.rs`, `single_object_dir` | scratch dir for `--emit=obj -o` | `BUSTY002` | `BUSTY006` |
| `pipeline.rs`, `Linker::archive` | `ar` could not be run, or the archive could not be written | `BUSTY002` "linking failed" | `BUSTY006` |
| `pipeline.rs`, `CcLinker::link` | `cc` could not be run, or the output could not be replaced | `BUSTY002` "linking failed" | `BUSTY006` |
| `pipeline.rs`, `CcLinker::merge_relocatable` | `cc -r` could not be run | `BUSTY002` "linking failed" | `BUSTY006` |
| `pipeline.rs`, `read_externs` | a `--extern` metadata image could not be read | `BUSTY002` | `BUSTY006` |
| `pipeline.rs`, `read_externs` | the image is from another build (rebuild the dependency) | `BUSTY002` | `BUSTY006` |
| `pipeline.rs`, `load_module` / `load_module_at` | a `mod` file that exists could not be read (permission, a device) | `E0583` | `BUSTY006` |
| `pipeline.rs`, `read_input` | the crate root could not be read (permission, a device) | `BUSTY002` | `BUSTY006` |
| `codegen`, `assemble` (child) | the `.ll` could not be written | `BUSTY001` | `BUSTY006` |
| `codegen`, `assemble` (child) | `llc`/`clang` could not be run | `BUSTY001` | `BUSTY006` |
| `codegen`, `assemble` (child) | the assembler wrote no object | `BUSTY001` | `BUSTY006` |
| `codegen`, LLVM target machine | no machine for the triple | `BUSTY001` | `BUSTY006` |
| `codegen/helper.rs` | the assembler helper is missing, would not start, or its pipe broke | `BUSTY001` | `BUSTY006` |
| `busty-macro-host`, `HostProcess::spawn` | the proc-macro host could not be started | `BUSTY002` | `BUSTY006` |
| `busty-macro-host`, `ProcMacroCrate::load` | the dylib could not be read or `dlopen`ed | `BUSTY002` | `BUSTY006` |
| `main.rs` | the compile thread could not be spawned (exit 2, uncoded) | — | `BUSTY006`, exit 2 |
| `doctest.rs` | the doc-test scratch directory could not be created (exit 2, uncoded) | — | `BUSTY006`, exit 2 |

`busty_codegen` and the driver hand errors back as one `String`, so the class
travels as a prefix (`busty_codegen::HOST_FAILURE_PREFIX`, `"host: "`), exactly as
`CODEGEN_REFUSAL` (`"refused: "`) already did for a declined shape. Three classes
reach the link step's one message and the prefix is what separates them.

### The machine, decided from the error kind — `read_failure`

A source file that could not be read is three different things, and one function
(`busty_diag::read_failure`) decides which: `NotFound` and `InvalidData` are facts
about the *program* (it named a file that is not there, or one that is not text),
and anything else is the machine.

| where | the read | before | after |
|---|---|---|---|
| `pipeline.rs`, crate root | missing | `BUSTY002` | `BUSTY003` (rustc: "couldn't read …", no code) |
| `pipeline.rs`, crate root | not UTF-8 | `BUSTY002` | `BUSTY003` (rustc: "stream did not contain valid UTF-8", no code) |
| `pipeline.rs`, crate root | permission, device | `BUSTY002` | `BUSTY006` |
| `pipeline.rs`, stdin | unreadable | `BUSTY002` | `BUSTY003` |
| `pipeline.rs`, `mod` | missing | `E0583` | `E0583` (rustc's "file not found for module") |
| `pipeline.rs`, `mod` | not UTF-8 | `E0583` | `BUSTY003` |
| `pipeline.rs`, `mod` | permission, device | `E0583` | `BUSTY006` |
| `syntax`, `mod` in a macro's output | all three | `E0583` | same split |
| `syntax`, `include!` (item and statement) | missing | `BUSTY002` | `BUSTY003` (rustc: "couldn't read", no code) |
| `syntax`, `include!` | not text / permission | `BUSTY002` | `BUSTY003` / `BUSTY006` |
| `syntax`, `include_str!` / `include_bytes!` | all three | `BUSTY002` | `BUSTY003` / `BUSTY006` |
| `syntax`, `resolve_include` | the path names no file | `BUSTY002` | `BUSTY003` |

### This compiler — `BUSTY001`, a defect

| where | the operation | before | after |
|---|---|---|---|
| `pipeline.rs`, link | `cc`/`ar` **ran and rejected** the objects this build made | `BUSTY002` "linking failed" | `BUSTY001` |
| `pipeline.rs`, `merge_relocatable` | a linker that cannot merge objects | `BUSTY002` | `BUSTY002` (`refused: ` prefix — a declined shape, not a host) |

A linker rejection is our defect and not the machine's: the only thing in that
link is the object files this compiler produced, and `cc`'s own words are carried
in the sentence, so `undefined reference to busty_map_insert` (ours) and
`cannot find -lc` (the host's) are both readable in one line. A tool that could
not be *started* is the machine and takes `BUSTY006`.

## The refusal table, re-read

`compiler/corpus/refusals.tsv` asserts one code per program. Thirty-one of its
rows were programs `rustc` also refuses, which made "not implemented in this
build" name the wrong actor. They were settled one at a time, against
`rustc 1.99.0` as the oracle:

- **recoded to rustc's own code** where the construct is invalid in every shape —
  `E0277` (a bare slice place, a field with no size), `E0391` (a const cycle),
  `E0106` (`fn f() -> &[u8]` with no source), `E0515` (a returned borrow of a
  local), `E0573` / `E0747` (a constant or const parameter where a type belongs),
  `E0539` (a malformed `cfg!` predicate);
- **recoded to `BUSTY003`** where rustc refuses with no code at all — a chained
  comparison, a struct literal in a loop head, a macro used above its definition,
  a generic parameter in a const operation, a non-trailing default, a not-general
  enough higher-ranked bound, a `||` beside a `let`;
- **the fixture repaired** where the site is a genuine surface gap and the program
  was invalid for an unrelated reason: `static mut` and `#[no_mangle]` need the
  `unsafe` forms edition 2024 requires, an annotated array needs an initialiser of
  its own length, a capturing closure needs `mut`, `[count(); 2]` needs a `const
  fn count`, `HashMap` needs a key type rustc can hash, `mem::take` needs a
  `Default`, and two turbofish lists need a call rustc accepts;
- **left alone** where reverting was the honest answer: `fn f(&self) -> &mut T {
  loop {} }` is legal Rust, so the site that refuses a `&mut` return from a `&`
  receiver stays `BUSTY002` — it is a surface this build lacks, not a verdict.

The `BUSTY003` const is now named `UNCODED` rather than `LITERAL_OUT_OF_RANGE`:
it had been carrying five classes under the name of its first member, which is how
the table came to promise "not implemented" for a program that does not parse.

## Two rows deleted, and what answers for the deletion

`resolve::ty_of` refused an array and a slice of a zero-sized type:

```rust
Some(ElemTy::Adt(def)) if res.layout(def).is_some_and(|layout| layout.is_zst()) => { … }
```

Both arms are gone, and the reason is that a zero-sized element is now a shape this
build carries rather than one it declines. Two corpus cases are what they are
answerable to:

- `conformance/corpus/arrays/zst_array_after_a_layout.rs` — `struct S { a: [u8;
  size_of::<Z>()] }` beside `fn f(x: [Z; 2])`;
- `conformance/corpus/arrays/zst_slice_after_a_layout.rs` — the same, with `fn g(x:
  &[Z])`.

Each prints `0 2` under rustc, and each refused with the old sentence on a build of
this tree with the arms restored behind a marker.

**The guard was reachable, and saying otherwise was wrong.** `len_intrinsic` pushes
an ADT's layout *on demand* (`busty-resolve/src/lib.rs`, the `res.layouts.push` in
the constant evaluator), so a crate that names `size_of::<Z>()` earlier in the pass
has the row in the table by the time a later signature's array or slice element is
resolved. A probe that only wrote `fn f(x: [Z; 2])` in a crate where nothing had
asked for `Z`'s layout sees an empty table and no refusal, which is what made an
earlier draft of this document claim the arms were dead. They were not: the order is
the whole of it, which is why the cases pin the order.

## What this does not cover

`typeck` still refuses `let r = &Z;` — a borrow of a zero-sized temporary — with "a
borrow of a temporary", and `rustc` builds it. `let s: &[Z] = &[Z, Z];` compiles and
prints the right length on both compilers, so the slice coercion is *not* the gap;
the live one is the borrow of a temporary, which stays `BUSTY002` because a surface
this build lacks is what it is.
