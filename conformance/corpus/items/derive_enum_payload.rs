// kind = "pass"
// stdout = "true\nA(Inner { x: 1, y: 2 }) false true false\ntrue false\n"
// exit = 0
//
// The builtin derives on an enum whose payload is a struct: `Clone`, `Debug`,
// `PartialEq`/`Eq`, `PartialOrd`/`Ord` and `Hash` all bind the payload through
// the `&self` match as a reference and operate on it there — the shape of
// anstyle's `Color::Ansi(AnsiColor)`, which the derives refused by name until
// a payload could bind through a reference at all.
// ---
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Inner {
    x: u64,
    y: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Outer {
    A(Inner),
    B(u64),
    C,
}

fn hash_of(value: &Outer) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn main() {
    let a = Outer::A(Inner { x: 1, y: 2 });
    let b = a.clone();
    println!("{}", a == b);
    println!("{:?} {} {} {}", a, a < b, a <= b, a > Outer::C);
    println!("{} {}", hash_of(&a) == hash_of(&b), hash_of(&a) == hash_of(&Outer::A(Inner { x: 1, y: 3 })));
}
