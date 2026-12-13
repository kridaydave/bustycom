# BUST-259 (unit 2) — `BTreeSet::range`, and a table that owns its text keys

Base master `03179817`. The model itself landed in #445 on `8667db8` (insert, duplicate
insert, remove, empty iteration, `clear`, a named refusal for every unmodelled method, the
refusal row already promoted to `pass`). This unit adds the two things that were still
missing against the brief: `range`, and a destructor that reaches the elements.

## `range`

A range on a sorted table is two binary searches plus the walk the set already has.
`busty_btree_bound(table, key, after)` answers the index a bound's key would be inserted
at — `busty_btree_at`'s insertion point — and `after` moves it past an equal key, which is
the inclusive upper end. The loop is then `key_at` from the start index to the stop index.
All four ends rustc's `RangeBounds` gives a set are modelled (`a..b`, `..b`, `a..`, `..`),
plus the inclusive end, and a range written into a local rather than at the call is
refused by name rather than guessed:

```
error[BUSTY002]: a `BTreeSet::range` over a range this build does not read (write `a..b`, `a..`, `..b` or `..` at the call)
```

Byte-identical to rustc on every shape, including `4..4` and `10..` printing nothing and a
`&str` range ordering by content.

## The destructor reaching its elements

Two defects, both pre-existing and both invisible to a printed value:

| defect | how it showed | fix |
|---|---|---|
| a table freed its blocks and nothing inside them, so a `String` key's buffer leaked — on drop, on `clear`, on `remove`, and on an insert that found the key already there | 40 rounds of a `BTreeSet<String>` leaked **700 bytes in 150 blocks** | ownership travels with the table: `busty_btree_new` takes it, and `remove`, `clear`, a present-key `insert` and `free` each give the buffer back. `BTreeMap`'s `String` keys get the same treatment from the same code |
| iterating a text-keyed set bound each element as an owning `String`, so the end of every turn freed the buffer the table still held | valgrind: **invalid free** on `for w in &s` | the binding is the borrowed view of the text (`Ty::Str`), which is what rustc's `&String` is; the map's key binding follows the same rule |

Both verified with `valgrind --leak-check=summary` on nine programs (drop-only, clear, remove,
duplicate insert, struct field, move-then-iterate, twice-cleared, map + set together,
20-round stress): **0 bytes in use at exit, 0 errors** — where the same programs before the
change were 700 bytes / 150 blocks and an invalid free.

One limitation this build still has, stated rather than papered over: a `String`
**temporary** passed as an argument is not dropped anywhere in this compiler
(`println!("{}", String::from("x"))` leaks a byte), so `s.range(String::from("a")..String::from("b"))`
lends two endpoints that never come back. It is the general temporary-drop gap, not the
table's, so the new cases use scalar and `&str` bounds.

## Cases

Both `pass`, both written before the change they describe and byte-for-byte against rustc:

- `conformance/corpus/crate/std_btreeset_range.rs` — every end, the inclusive end, and the
  two empty edges; also `&str` range ordering.
- `conformance/corpus/crate/std_btreeset_text.rs` — a `String` set: content order, duplicate
  insert, the borrowed spelling of `contains`/`remove`, iteration, `clear`; and a `&str` set
  with a duplicate.

No derived file is touched: `scoreboard.json` and `floor.json` are the writer's.

## Gates

Binary `compiler/target/debug/bustc`, **md5 `f6b7b12d3b7c6f274dc3a8139450fe2f`**, mtime
`2026-12-13T12:54:26Z`, newer than every `.rs` in the diff; embedded runtime
`std_runtime.c sha256=3c78c70a0ea56cb301cf27078dc644e5bb64a270ebf81e5087574203adedd2ad`,
which matches the file on disk (`bustc -vV` reports it).

- `cd compiler && cargo test -- --test-threads=1` — exit 0.
- `./scripts/check_derived.py --check` — `{"ok": true, "problems": []}`.
- `./busty selftest --text` — 894 tests, 0 failures, 0 errors.
- `python3 scripts/conformance.py --gate --bustc <abs>/compiler/target/debug/bustc` — exit 0,
  **941 cases: 860 passed, 81 refused, 0 failed**, no reasons. Master's floor is 833 / 764.
  The fmt promote row that reddened this gate in the previous unit is gone from master.

## Memory, on the graded class

`scripts/head_to_head.py --bins hello` with the release binary, host `cox.local` (AMD EPYC,
1 thread, kernel 6.1.158+), load 0.96–1.00 at the start of every arm, 3 reps with 1 warmup,
interleaved and order-alternating:

| basis | rustc 1.96.1 (`31fca3adb`) | bustc | ratio | range | reps |
|---|---|---|---|---|---|
| **page table** (`smaps_rollup` Rss peak, median) | 82.82 MB | 7.72 MB | **10.73x** | 10.724–10.734 | 2 paired |
| `VmHWM` (`process_hwm_kb`, median) | 82.05 MB | 6.34 MB | 12.94x | 12.613–12.958 | 3 paired |
| whole tree (carries the linker both arms spawn) | 128.4 MB | 17.9 MB | 7.15x | 7.141–7.169 | 3 paired |

Measured with `compiler/target/release/bustc`, **md5 `f1060195bfbdc028ccc685d348288a2f`**,
mtime `2026-12-13T13:10:06Z` (sha256 `71c20fe3…`), against `rustc 1.96.1 (31fca3adb
2026-06-26)` read by the harness in the arm's own directory. The `hello` rung builds no table
at all, so this row is a non-regression statement, not a claim: 10.73x page-table / 12.94x
VmHWM today against the 10.70x the brief quotes, and the difference is inside the
instrument's own floor. The only memory this change can cost is 8 bytes in one heap block
per live table (the ownership flag in `busty_btree`).
