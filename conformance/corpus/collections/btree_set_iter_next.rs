// kind = "pass"
// stdout = "a\nb\n1 left\nhint 1 1\n"
// exit = 0
//
// `btree_set::Iter`: the walk as a value a program names, holds in a field and
// steps. It is rustc's answer to `BTreeSet::iter` when the position writes the
// type — `quote` names it as the `Iter` of its `RepAsIteratorExt` impl for
// `BTreeSet<T>` (`src/runtime.rs:159`) — and `next` hands out `&T` in the table's
// own key order, `c` after `a` because the inserts were scrambled.
//
// Every other position keeps the borrow a `for` loop walks; that path is pinned by
// `collections/set_by_value_order.rs` and is untouched by this one.
// ---
use std::collections::btree_set;
use std::collections::BTreeSet;

struct Walk<'a> {
    iter: btree_set::Iter<'a, String>,
}

fn main() {
    let mut s: BTreeSet<String> = BTreeSet::new();
    s.insert("b".to_string());
    s.insert("a".to_string());
    s.insert("c".to_string());
    let mut w = Walk { iter: s.iter() };
    match w.iter.next() {
        Some(k) => println!("{}", k),
        None => println!("none"),
    }
    match w.iter.next() {
        Some(k) => println!("{}", k),
        None => println!("none"),
    }
    println!("{} left", w.iter.len());
    let (low, high) = w.iter.size_hint();
    match high {
        Some(high) => println!("hint {} {}", low, high),
        None => println!("hint {} none", low),
    }
}
