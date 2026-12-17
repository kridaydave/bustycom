// kind = "pass"
// stdout = ":0 a:1 ab:2 z:26 \nSome(1) Some(2)\nNone true\n4\nSome(1) Some(11)\nSome(22)\nSome(0)\n3 None\n99\n4\na ab z 3 true\n"
// exit = 0
//
// A text key behind one reference: `BTreeMap<&String, _>` and `BTreeSet<&String>`
// order by the text the key points at, which is rustc's order for them — `impl
// Ord for &T` delegates to the pointee, so `&String` sorts as `String` does.
//
// The rule this pins is the table's: a key's order is read off the key's own
// shape — an integer, a `bool`, a `char`, a `&str`, a `String` — and never off an
// `Ord` implementation, which is not a bound the checker can instantiate. `&str`
// was already a reference to text, so a reference to the text's *owner* is the
// same order read one pointer further: the slot is the one word the borrow is,
// and `busty_btree_cmp` steps it to the two words a text key's slot holds. The
// table owns nothing here, as it owns nothing for a `&str` key.
//
// A lookup stays as narrow as rustc's: `get(&s)` for an `s: String` is rustc's
// `Q`, the `String` reached through `Borrow`, and `get("a")` on this key is
// refused —
// rustc's `E0277`, this build's `E0308` — rather than widened to the text. That
// half is `btree_text_ref_key_lookup_refused`.
//
// Pinned here on both the map and the set: content order with the shorter key
// first (`""` < `a` < `ab` < `z`), `get` hit and miss, `insert`'s replaced value,
// `contains_key`, `remove`, `len`, `get_mut` writing through, `entry`/`or_insert`,
// and iteration — which binds the key as the `&str` view a `String` key already
// binds, rustc's `&&String` being a reference this build does not carry.
// ---
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let z = String::from("z");
    let a = String::from("a");
    let ab = String::from("ab");
    let empty = String::from("");
    let mut m: BTreeMap<&String, i64> = BTreeMap::new();
    m.insert(&z, 26);
    m.insert(&a, 1);
    m.insert(&ab, 2);
    m.insert(&empty, 0);
    for (k, v) in m.iter() {
        print!("{}:{} ", k, v);
    }
    println!("");
    println!("{:?} {:?}", m.get(&a), m.get(&ab));
    let missing = String::from("q");
    println!("{:?} {}", m.get(&missing), m.contains_key(&ab));
    println!("{}", m.len());
    let old = m.insert(&a, 11);
    println!("{:?} {:?}", old, m.get(&a));
    if let Some(v) = m.get_mut(&ab) {
        *v = 22;
    }
    println!("{:?}", m.get(&ab));
    println!("{:?}", m.remove(&empty));
    println!("{} {:?}", m.len(), m.get(&empty));
    let e = m.entry(&missing).or_insert(99);
    let ev = *e;
    println!("{}", ev);
    println!("{}", m.len());

    let mut s: BTreeSet<&String> = BTreeSet::new();
    s.insert(&z);
    s.insert(&a);
    s.insert(&ab);
    for v in &s {
        print!("{} ", v);
    }
    println!("{} {}", s.len(), s.contains(&ab));
}
