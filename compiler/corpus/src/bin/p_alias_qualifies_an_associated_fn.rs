// An alias is a name for the type it stands for, so a path through it reaches
// that type's associated functions: `S::new()` for `type S = String` is
// `String::new()`, `M::new()`/`M::default()` for `type M = BTreeMap<String, u8>`
// is the table's own, and a chain (`Top` -> `Mid` -> `Base`) ends at one type.
// serde_json 1.0.157's first wall is this shape at `map.rs:53`
// (`MapImpl::default()` where `type MapImpl<K, V> = BTreeMap<K, V>`).
use std::collections::BTreeMap;

mod words {
    pub type Words = Vec<String>;
    pub type Word = String;
}

type Base = Vec<u8>;
type Mid = Base;
type Top = Mid;
type S = String;
type M = BTreeMap<String, u8>;

fn main() {
    let mut v: Top = Top::new();
    v.push(7);
    let b: Base = v;
    println!("{}", b.len());
    let s: S = S::from("hello");
    println!("{}", s.len());
    let mut m: M = M::new();
    m.insert(S::from("a"), 2);
    println!("{}", m.len());
    let empty: M = M::default();
    println!("{}", empty.len());
    let mut w: words::Words = words::Words::new();
    w.push(words::Word::from("x"));
    println!("{}", w.len());
}
