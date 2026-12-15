// kind = "pass"
// stdout = "3\n3\n1\n2\n"
// exit = 0
//
// `alloc::vec::IntoIter<T>` by name: the shipped type holds the vector it was
// made from, so `next` takes from the front and `next_back` from the back of the
// one buffer, and `len` is what is left between them — the same answers rustc's
// cursor gives for the same source. The value is built in an expected-type
// position — a struct field whose type names the iterator — and stepped through
// that field from both ends.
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
