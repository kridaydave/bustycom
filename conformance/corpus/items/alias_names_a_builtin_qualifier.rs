// kind = "pass"
// stdout = "1\ntrue\n1\n0\n"
// exit = 0
// ---
// A `type` alias is a name for the type it stands for, and rustc normalises the
// name wherever a type is read — including as the qualifier of an associated
// function whose target is a built-in this build models as a shape rather than as
// a declaration. `S::new()` for `type S = String` is `String::new()`, `V::new()`
// for `type V = Vec<u8>` is the vector's, and `M::new()`/`M::default()` for
// `type M = BTreeMap<String, u8>` are the table's: the constructor tables below
// are keyed on the *def* the name reaches, never on its spelling.
//
// serde_json 1.0.157's first wall is this shape: `map.rs:53` writes
// `MapImpl::default()` where `type MapImpl<K, V> = BTreeMap<K, V>`, and this
// build refused it as `no function or associated item named `default` found for
// type` — a sentence with no type name in it, for a program rustc compiles.
use std::collections::BTreeMap;

type S = String;
type V = Vec<u8>;
type M = BTreeMap<String, u8>;

fn main() {
    let mut v: V = V::new();
    v.push(1);
    println!("{}", v.len());
    let s: S = S::default();
    println!("{}", s.is_empty());
    let mut m: M = M::new();
    m.insert(S::from("a"), 2);
    println!("{}", m.len());
    let empty: M = M::default();
    println!("{}", empty.len());
}
