// kind = "pass"
// stdout = "3\n3\n1\n2\n"
// exit = 0
//
// `alloc::vec::IntoIter<T>` by name: this build's iterator is the vector a chain
// materialised, so the type is that vector's own (an alias, not a second
// representation) and `next`/`next_back`/`len` are the vector's takes from the
// front and the back and its length — the same answers rustc's cursor gives for
// the same source.
// ---
extern crate alloc;

use alloc::vec::{self, Vec};

struct Holder {
    rest: vec::IntoIter<i64>,
}

fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    let mut it = Holder { rest: v.into_iter() };
    println!("{}", it.rest.len());
    match it.rest.next_back() {
        Some(x) => println!("{}", x),
        None => println!("none"),
    }
    match it.rest.next() {
        Some(x) => println!("{}", x),
        None => println!("none"),
    }
    match it.rest.next() {
        Some(x) => println!("{}", x),
        None => println!("none"),
    }
}
