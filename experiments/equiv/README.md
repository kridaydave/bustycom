# equiv — the equivalence gate

`scripts/equiv.py` answers the question a second compiler must pass: *does this
produce the same results as rustc?* It is runnable today. There is no second
compiler yet, so today it runs as its own smoke test: both halves are rustc
1.96.1, and the proof that the harness is not a rubber stamp is the null test
(identical, character for character) and the mutation test (one flipped constant
and one shifted column, both caught).

```
./scripts/equiv.py --reference "$(rustc --print sysroot)/bin/rustc" --suite all --text
./scripts/equiv.py --reference rustc-1.96.1 \
    --candidate thin=./target/release/rustc --suite all --out memory/equiv --text
```

One JSON object on stdout, `equiv.json` under `--out`. Exit 0 when the harness's
own checks pass and every case agrees, 3 when a comparison differs or a
self-check fails, 2 on bad input — including an empty corpus, which can never
pass.

## What is compared

| suite | cases | what equality means |
|---|---|---|
| `object` | `crates/*.rs` × `-Copt-level=0,3` | the emitted object file is byte-identical, or the case is `unavailable` and the gate fails on it |
| `diag` | `diagnostics/*.rs`, one per error class | level, code, message and every span's line **and column** are identical after paths are normalised |
| `ui` | `--ui-count` files from rustc's `tests/ui/typeck` at the reference tag | every diagnostic is identical, and the file's `//~ ERROR` annotations are reproduced |

The object suite compiles with `--crate-type=lib --emit=obj -Ccodegen-units=1
-Cmetadata=equiv --cap-lints=allow`, so the only variables are the compiler and
the optimisation level.

A row of the object suite has one of three verdicts: `identical`, `differing`, or
`unavailable`. A comparison needs an object from **both** compilers; a case where
either side produced none is `unavailable`, names the side and the refusal, and is
neither a match nor a difference — the gate fails and lists the case by name. A
refusal is a wall in this build (a case for the conformance corpus and the wall
census) or a broken fixture, and no codegen claim can be made from it. The
fixtures themselves avoid constructs the build refuses, each of them named in the
commented header of the file that had to drop one.

When an object differs, the harness emits LLVM IR from
both compilers and compares it up to symbol and SSA naming (metadata
attachments, attribute-group ids, mangled names and local names are folded), and
says which of the two happened:

- *IR identical up to naming* — the difference is names, attributes or metadata.
- *IR differs* — the machine code differs, and the first differing function and
  line are named.

A compiler that cannot emit IR at all (`--emit=llvm-ir` is a wall in this build)
leaves its differences unexplained, and the row says which compiler produced no
IR rather than blaming both.

Neither is tolerated automatically. A difference passes only when
`known-differences.json` names its cause for that case:

```json
{
  "differences": {
    "arith.rs@o3": "legacy vs v0 symbol mangling only; IR identical up to naming"
  }
}
```

## The diagnostics corpus

| file | class | code |
|---|---|---|
| `type_mismatch.rs` | value of the wrong type | E0308 |
| `unresolved_path.rs` | a name that does not resolve | E0433 |
| `borrow_move.rs` | use after move | E0382 |
| `borrow_conflict.rs` | mutable and shared borrow at once | E0502 |
| `trait_bound.rs` | a type that does not meet its bound | E0277 |
| `missing_field.rs` | a struct literal that leaves a field out | E0063 |
| `lifetime.rs` | a borrow that outlives its owner | E0515 |
| `utf8_column.rs` | a type error after multi-byte text | E0277 |

Each file carries `//~ ERROR E0xxx` on the line the error starts on, so the
corpus checks itself: a file whose error moved or vanished fails the annotation
match before any comparison to a second compiler happens. `utf8_column.rs` is
the column-accuracy case: rustc reports its `+` at line 7 **column 23**, while
the byte offset of the same token is **25** (absolute byte 343, the number the
flat store's span carries), because two `é` earlier in the line are two bytes
each.

## The UI subset

`--ui-count N` lists `tests/ui/typeck` at the reference tag through the GitHub
contents API, fetches the first N files that do not need an auxiliary crate,
nightly flags or a build feature, and caches them under
`~/.capy/work/equiv-ui/<tag>/`. The harness parses compiletest's `//~`, `//~^`
and `//~|` annotations and compares the per-file outcome. Conformance (does the
compiler reproduce the annotations?) is reported per file; the *gate* is
differential (do both compilers produce the same diagnostics?), because that is
the question an equivalence harness asks. A file that needs something this
runner cannot provide is listed in `skipped` with its reason and never counted
as a pass.

## Running it against a compiler that really differs

```
./scripts/equiv.py --reference "$HOME/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc" \
    --candidate nightly="$HOME/.rustup/toolchains/nightly-x86_64-unknown-linux-gnu/bin/rustc" \
    --suite object,diag,ui --text
```

That run is the harness's second proof: rustc 1.96.1 against 1.102.0-nightly
turns every object case red, 3 of 8 diagnostics, and 5 of 12 UI files — with the
differing case named in each row. A harness that reports "equal" on everything
would pass the nightly run, and this one does not.
