// kind = "pass"
// stdout = "3 true false\n1 2 3 \nfalse true\ntrue false\n2 3 7 \n(nothing above)\n0 true\n"
// exit = 0
//
// `std::collections::BTreeSet` was a `refuse` case — "`std::collections` ships as
// a module and `BTreeSet` is not built in it" — and the item exists now, so the
// claim moves with it. A sorted set's iteration order is its definition, so the
// model is exact rather than approximate: the set is the `BTreeMap` table at
// value width 0, and every answer here is rustc's byte for byte.
//
// The case pins the properties that separate a set from a list with a
// membership scan: insertion order (`3 1 2`) that is not iteration order
// (`1 2 3`), a duplicate insert answering `false` and leaving the length alone
// (`false true` for `insert(2)`, `insert(7)`), `remove` answering `true` once
// and `false` after, an empty set's iteration printing nothing, and `len` after
// `clear`. The key type is `i64`; `std_btreeset_unordered_key` is the other
// half, a key this build does not order, which must refuse by name rather than
// iterate in the wrong order.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut s: BTreeSet<i64> = BTreeSet::new();
    s.insert(3);
    s.insert(1);
    s.insert(2);
    s.insert(2);
    println!("{} {} {}", s.len(), s.contains(&2), s.contains(&9));
    for v in &s {
        print!("{v} ");
    }
    println!("");
    println!("{} {}", s.insert(2), s.insert(7));
    println!("{} {}", s.remove(&1), s.remove(&1));
    for v in &s {
        print!("{v} ");
    }
    println!("");
    let empty: BTreeSet<i64> = BTreeSet::new();
    for v in empty.iter() {
        print!("{v} ");
    }
    println!("(nothing above)");
    s.clear();
    println!("{} {}", s.len(), s.is_empty());
}
