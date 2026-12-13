// kind = "pass"
// stdout = "3 4\n"
// exit = 0
//
// A whole `Option<Inner>` field moved out of its struct, where `Inner` holds a
// `Vec<u8>`: the `Option` arm of the same question, and the shape an `Option` field
// of an owning payload had before the predicate recursed through it. The match on
// the moved option reads the payload out of the value the move left behind rather
// than the struct's slot, and the struct's tail is still its own.
// ---
struct Inner {
    v: Vec<u8>,
}

struct S {
    maybe: Option<Inner>,
    tail: i64,
}

fn main() {
    let s = S { maybe: Some(Inner { v: vec![9u8; 3] }), tail: 4 };
    let m = s.maybe;
    match m {
        Some(i) => println!("{} {}", i.v.len(), s.tail),
        None => println!("none"),
    }
}
