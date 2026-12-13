// kind = "error"
// code = "E0508"
//
// The array arm of the same read: `a.bags[0]` where the element owns a buffer. rustc
// refuses with E0508 ("cannot move out of type `[Bag; 2]`, a non-copy array") — its
// two codes differ by container, and this build now names both by rustc's own words.
// The element-type question is the one recursive predicate, so a `HashMap` element
// and a struct holding a `Vec` are refused by the same arm as a `Vec` element is.
// ---
struct Bag {
    v: Vec<u8>,
}

struct A {
    bags: [Bag; 2],
}

fn main() {
    let a = A { bags: [Bag { v: vec![1u8; 3] }, Bag { v: vec![2u8; 4] }] };
    let b = a.bags[0];
    println!("{}", b.v.len());
}
