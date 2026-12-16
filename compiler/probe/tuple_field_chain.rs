// A place whose tail is tuple indices: `t.0.0` through a user `Deref`, `o.0.0` on
// plain nesting, a mixed chain, and a method call on the tail. The lexer reads
// `0.0` as one float literal, so the parser has to split it after the dot the way
// rustc does — and it has to do that inside `println!`'s argument list, which the
// fast parser judges on its own before any fallback can.
use std::ops::Deref;

struct Meters(i64);

struct Trip(Meters);

impl Deref for Trip {
    type Target = Meters;

    fn deref(&self) -> &Meters {
        &self.0
    }
}

struct Inner(i64);

struct Outer(Inner);

struct Named {
    b: i64,
}

struct Two {
    a: Named,
}

struct Pair(Inner, i64);

fn main() {
    let t = Trip(Meters(21));
    println!("{}", t.0.0);
    let o = Outer(Inner(7));
    println!("{}", o.0.0);
    println!("{}", o.0.0.to_string());
    let pair = Pair(Inner(5), 6);
    println!("{} {}", pair.0.0, pair.1);
    let x = Two { a: Named { b: 3 } };
    println!("{} {}", x.a.b, format!("{}", t.0.0));
    assert_eq!(o.0.0 + t.0.0, 28);
}
