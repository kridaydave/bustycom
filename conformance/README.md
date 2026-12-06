# The conformance corpus

Does busty produce the same program as rustc, on the same source? Every case in
`corpus/` asks that, and `../scripts/conformance.py` answers it by building the
case twice — once with the system `rustc`, once with `bustyc` behind `RUSTC=` — and
running both executables.

Adding a case is adding a file. `corpus/<category>/<name>.rs` is one crate source
with a header of `// key = value` lines above a `// ---` line:

```rust
// kind = "pass"
// stdout = "hello\n"
// exit = 0
// ---
fn main() { println!("hello"); }
```

The directory is the category (`slice`, `items`, `macros`, `expr`, `crate`,
`errors`), the file name is the case name, and the header is the whole contract.

| key | required | what it is |
|---|---|---|
| `kind` | yes | `pass`, `refuse`, or `error` |
| `stdout` | `pass`, `refuse` | the exact bytes rustc's binary writes, JSON-escaped |
| `exit` | `pass`, `refuse` | the exit code rustc's binary returns |
| `code` | `refuse`, `error` | the diagnostic code the case expects (`BUSTY002`, `E0601`, …) |

## The three kinds

- **`pass`** — busty must reproduce rustc's observable behaviour. Same stdout, byte
  for byte; same exit code. Anything else is a `failed`.
- **`refuse`** — the angle rustc accepts and busty does not implement yet. busty
  must stop with the coded diagnostic in `code` and emit nothing. That is a
  `refused`: a result, not a failure, and never counted as a pass.
- **`error`** — the program is invalid and rustc rejects it with `code`. busty must
  reject it with the same code. A refusal that agrees with rustc is a conformance
  pass.

## The three verdicts

| verdict | meaning |
|---|---|
| `passed` | the two compilers agreed, byte for byte |
| `refused` | busty stopped with a coded diagnostic and emitted nothing, so nothing was claimed |
| `failed` | a miscompile, a crash, a wrong output, or a refusal a build system cannot read |

Every `failed` carries a `reason`. `mismatch`, `wrong-code`, `silent-accept` and
`nocode` are compiler defects. `corpus-invalid` is a defect in the case itself —
rustc did not do what the header says — and it is checked on every run, so the
corpus cannot quietly record a wrong expectation.

## The floor

`floor.json` is the gate. `min_cases` stops the corpus shrinking: deleting a case
is not a way to pass. `min_passed` rises on the commit that implements more of the
language. `failed_exempt` is a named list of known defects, not a count, so a new
failure always fails the gate and a fixed one makes the gate ask to be tightened.

When a `refuse` case starts passing, the scoreboard marks it `promote`: flip its
`kind` to `pass` and raise `min_passed` in the same commit.

## Running it

```
./scripts/conformance.py --write     # run, write conformance/scoreboard.json, render the README
./scripts/conformance.py --check     # the page re-derives from the artifact
./scripts/conformance.py --mutate    # ... and every published number is gated
./scripts/conformance.py --gate      # run, then enforce floor.json   (CI)
```
