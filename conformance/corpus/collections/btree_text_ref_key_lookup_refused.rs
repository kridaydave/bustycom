// kind = "error"
// code = "E0308"
// rustc_codes = ["E0277"]
//
// The lookup on a `&String` key is not widened to the text. rustc's `get` is
// `get<Q: ?Sized>(&self, key: &Q) where K: Borrow<Q>`, and for `K = &String` the
// only `Q` it can name is `String` — `&String: Borrow<str>` is not an impl, so
// `m.get("a")` is `E0277` there. Here the key argument's type is the borrow the
// key is, so the same program is a type mismatch: refused, not answered.
//
// The code differs — this build has no trait-bound diagnostic, and says
// `E0308` where rustc says `E0277` — and `rustc_codes` records rustc's rather
// than hiding it: the row carries the divergence, and the day this build names
// rustc's code the case fails until the record is updated. What the case pins is that the shape is a *mismatch* either way: a
// build that read a `&str` as a key for a `&String` table would accept this
// program, and rustc does not.
// ---
use std::collections::BTreeMap;

fn main() {
    let a = String::from("a");
    let mut m: BTreeMap<&String, i64> = BTreeMap::new();
    m.insert(&a, 1);
    println!("{:?}", m.get("a"));
}
