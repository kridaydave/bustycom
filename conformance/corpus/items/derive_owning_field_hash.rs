// kind = "pass"
// stdout = "true true\nfalse\nfalse\nfalse\n"
// exit = 0
//
// `#[derive(Hash)]` over owning fields: a `String` hashes its bytes and then
// `0xff` (through `str`'s impl), a `Vec<String>` its length and then each element,
// an `Option<String>` a tag and then its payload, and a tuple hashes its elements
// in declaration order with nothing between them. The numbers are the hasher's, so
// the case compares hashes rather than printing them: equal values hash equal, and
// a change to any one field — the option's tag, the tuple's second number, a
// pushed element — moves it.
//
// The tuple row is what a walk without tuple support could not answer at all: it
// refused (`BUSTY002: … hashes an integer, a `char`, a `bool`, a `&str`, a
// `String` and a type with its own `Hash` impl`) about a `(u64, u64)`.
// ---
use std::hash::{Hash, Hasher};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Digest {
    text: String,
    texts: Vec<String>,
    tag: Option<String>,
    pos: (u64, u64),
}

fn hash_of(value: &Digest) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn main() {
    let a = Digest {
        text: String::from("alpha"),
        texts: vec![String::from("beta")],
        tag: Some(String::from("gamma")),
        pos: (1, 2),
    };
    let b = a.clone();
    println!("{} {}", a == b, hash_of(&a) == hash_of(&b));
    let mut c = a.clone();
    c.tag = None;
    println!("{}", hash_of(&a) == hash_of(&c));
    let mut d = a.clone();
    d.pos = (1, 3);
    println!("{}", hash_of(&a) == hash_of(&d));
    let mut e = a.clone();
    e.texts.push(String::from("delta"));
    println!("{}", hash_of(&a) == hash_of(&e));
}
