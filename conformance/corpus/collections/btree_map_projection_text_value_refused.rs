// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// The value written as a projection over the same type: `<S as Held>::Value` is
// `String` once the projection resolves, and the glue the release runs is the one
// the representative's own, not the path the program wrote.
// ---
// The value written as a projection over the same type. `<S as Held>::Value` is
// `String` once the projection is resolved, and the gate asks its question of the
// representative, so the sentence names the `String` it settled on rather than the
// path the program wrote.

use std::collections::BTreeMap;

trait Held {
    type Value;
}

struct S;

impl Held for S {
    type Value = String;
}

fn main() {
    let mut m: BTreeMap<&str, <S as Held>::Value> = BTreeMap::new();
    m.insert("k", String::from("v"));
    println!("{}", m.len());
}
