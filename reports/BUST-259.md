# BUST-259 — `BTreeSet` as an exact model

Master `8667db8`. The case `conformance/corpus/crate/std_btreeset.rs` was a `refuse`; it
is a `pass` now, in the same commit as the model, and a second case pins the key type
this build cannot order.

## What the model is

A `BTreeSet<T>` is the `BTreeMap` table at value width 0 — the same
`busty_btree_*` block in `compiler/crates/busty-driver/src/std_runtime.c`, allocated with
`vsize = 0`, so `_key_at` **is** the iteration and there is no value column to read. That is
what makes the model exact rather than approximate: a sorted set's iteration order is its
definition, and here it is the key order of the very table that holds it.

| phase | what was added |
|---|---|
| `busty-store` | `BuiltinKind::BTreeSet` (appended — this enum has no numeric code), and four intrinsics: `BTreeSetInsert`, `BTreeSetContains`, `BTreeSetRemove`, `BTreeClear`, appended after `WriteCharSpec` so no existing id moves. `is_btree()` covers them, which is what makes the link pull in the std runtime. |
| `busty-driver/prelude.rs` | `pub struct BTreeSet<T> { p: __ptr<u8> }` beside `BTreeMap`, in the `("collections", …)` block. |
| `busty-resolve` | `Builtins::btreeset`, located at `std::collections::BTreeSet`, and a fourteenth entry in `templates()`. |
| `busty-typeck` | `check_btreeset_ctor` (`new`), `check_btreeset_method` (`insert` → `bool`, `contains(&T)` → `bool`, `remove(&T)` → `bool`, `len`, `is_empty`, `clear`, `iter`), the `for v in &set` / `set.iter()` walk, and the tree-expression variants the walkers need. Key admission is the map's own `btree_key_width`: an integer, a `bool`, a `char`, a `&str` or a `String`, and anything else is refused by name. |
| `busty-mir` | `BTreeSetInsert` / `BTreeSetContains` / `BTreeSetRemove` / `BTreeClear` rvalues, `lower_for_btree_set` (the map's walk with the value column dropped), and the borrow-check read sets. |
| `busty-codegen` | the set arms in `btree.rs`; `busty_btree_clear` declared with the rest of the table's entry points; `BuiltinKind::BTreeSet` added to `needs_glue` and to the drop glue that calls `busty_btree_free`. |
| `std_runtime.c` | `busty_btree_clear`, and every value-column touch guarded so `vsize == 0` is a valid table: `realloc(p, 0)` would have freed the buffer and answered NULL, which the grow path reads as an allocation failure. |

### The reference receiver, which was broken for `BTreeMap` too

`serde_core` serialises a set from `&self`, so `self.len()` and `self.iter()` are calls
through a reference. Before this change every place-shaped btree operation took
`Operand::Copy(place.local)` — the *reference*, not the struct behind it — so `b.len()`
on a `&BTreeMap` died in codegen with `BUSTY001` ("a map operation over `&{struct}`"), an
internal-invariant code on a program rustc accepts. `btree::emit` now takes the receiver's
`Place` and reads the block through its projections, so a local, a field of one, a
`&BTreeSet` and a `&mut BTreeMap` are all the same table. `len` and `is_empty` also take
the borrowed form (`BTreeIter` / `BTreeSetIter`) that `HashMap::len` already used, because
the map's `len` passed the receiver expression itself and the borrow's type is not the
map's.

## The proof, byte for byte against rustc

Every program below was built twice — `rustc --edition 2021` and the branch's `bustc` —
and the two outputs compared with `diff`; all matched exactly.

| property | program | rustc and bustc printed |
|---|---|---|
| insertion order ≠ iteration order | `s.insert(3); s.insert(1); s.insert(2)` then `for v in &s` | `1 2 3 ` |
| duplicate insert returns "was it new" | `println!("{} {}", s.insert(2), s.insert(7))` | `false true` |
| empty set's iteration | `for v in empty.iter()` then a sentinel line | only the sentinel |
| `len` after `clear` | `s.clear(); println!("{} {}", s.len(), s.is_empty())` | `0 true` |
| removed key | `println!("{} {}", s.remove(&1), s.remove(&1))` | `true false` |
| key types this build orders | `BTreeSet<&str>`, `BTreeSet<String>`, `BTreeSet<char>`, `BTreeSet<bool>` | `apple fig pear 3`, `a`/`b`, `az`, `true 2` |
| a key type it does not | `BTreeSet<Point>` with `derive(Ord)` | refusal by name, below |

The `serde_core`-shaped surface — `len`, `insert`, `contains`, `remove`, `clear`,
`iter()` and `for v in &s`, all through `&self` / `&mut self` on a struct field, plus a
set returned from a function and one built in an inner scope — was built as one program
and matched rustc line for line.

The unordered key refuses with:

```
error[BUSTY002]: a `BTreeSet` of `Point` (this build orders an integer, a `bool`, a `char`, a `&str` or a `String`; an `Ord` implementation is not a bound it can check) is not implemented in this build
```

which is the sentence `BTreeMap` already says, naming the program's own type. The error
codes for programs rustc rejects match too: `E0502` for an `insert` inside `for v in &s`,
`E0596` for `insert` through an immutable binding, `E0282` for `BTreeSet::new()` with no
annotation, and `first()` is refused by name as unimplemented.

## The cases

- `conformance/corpus/crate/std_btreeset.rs` — `kind = "pass"`, `refuse` → `pass` in place,
  with the promotion recorded in its header. It pins the order, the duplicate insert, both
  `contains` answers, the removal, the empty iteration and `len` after `clear`. Its header
  `stdout` is rustc's bytes for the file's own source.
- `conformance/corpus/crate/std_btreeset_unordered_key.rs` — new, `kind = "refuse"`: the
  struct key rustc accepts and this build must decline by name.

`min_refusals` / `min_passed` are untouched: the corpus grows by one case and one pass, and
the floor is the writer's file.

## Gates

- `cd compiler && cargo test -- --test-threads=1` — every suite ok, exit 0.
- `./busty selftest --text` — 832 tests, 0 failures, 0 errors.
- `./scripts/check_derived.py --check` — `{"ok": true, "problems": []}`.
- `python3 scripts/conformance.py --gate --bustc <abs>/compiler/target/debug/bustc` —
  863 cases: 790 passed, 73 refused, 0 failed, against master's floor of 833 cases / 764
  passed. The run reports one failure of the gate rule and it is master's, not this
  branch's, see below.

### One pre-existing master failure, proved with master's own binary

The gate exits FAILED on `conformance/corpus/fmt/char_width_refused.rs`: "now compiles and
matches rustc: a refusal the compiler outgrew must be promoted to `pass` and `min_passed`
raised in the same commit". This branch touches nothing that formats a `char`. The proof:

```
# bustc built from origin/master (8667db8), md5 8b24e568eafa6347c6ca3100ceae6048
$ <master>/bustc char_width_refused.rs --edition 2021 -o cw_base && ./cw_base | od -c
0000000           x   |   x           |       x       |  \n
```

master's compiler compiles the case and prints rustc's bytes, so the refusal is already
outgrown on master. Running `--gate` from the master worktree with that binary exits the
same way, with the same single reason and no other:

```
862 cases: 789 passed, 73 refused, 0 failed
FAILED — conformance/corpus/fmt/char_width_refused.rs now compiles and matches rustc: ...
```

This branch's run is that row plus its own: `862 + 1` case (the new refusal), `789 + 1`
passed (the promoted set case), `73` refused unchanged. The other four refusal cases `#422`
added still refuse. Master's committed scoreboard is also older than its corpus — 833 rows
against 862 cases, last writer run #402 while `#422` added the fmt cases — so this is the
derive writer's promotion duty, and this branch does not touch
`conformance/scoreboard.json` or `floor.json`.
