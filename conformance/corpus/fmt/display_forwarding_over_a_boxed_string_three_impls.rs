// kind = "pass"
// stdout = "alpha\nbeta:2\ngamma:3\n"
// exit = 0
// ---
// Three `Display` impls over `Box<String>` in one crate, each forwarding to the
// text its box owns. Every one of them is a shape the corpus already carries
// alone, and every one alone compiles: what this file pins is the *count*.
//
// Red on master (`5269f4a4`) with `BUSTY001: a store of 24 bytes into a 8-byte
// destination (%g1)` — and the store is right. A body's temps start again at
// zero, so `%g1` is a `Vec` glue's field cursor in one glue and, in the next, the
// pointer a `Box` hands its pointee, and the store-width self-check read that one
// name across the whole module. See `display_forwarding_over_a_boxed_string.rs`
// for the one-impl end of the scale.
use std::fmt;

struct A(Box<String>);
struct B(Box<String>, i64);
struct C(Box<String>, Vec<i64>);

impl fmt::Display for A {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl fmt::Display for B {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.0, self.1)
    }
}

impl fmt::Display for C {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.0, self.1.len())
    }
}

fn main() {
    let a = A(Box::new(String::from("alpha")));
    let b = B(Box::new(String::from("beta")), 2);
    let c = C(Box::new(String::from("gamma")), vec![1, 2, 3]);
    println!("{}", a);
    println!("{}", b);
    println!("{}", c);
}
