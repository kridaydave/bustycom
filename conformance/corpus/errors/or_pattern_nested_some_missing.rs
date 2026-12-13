// kind = "error"
// code = "E0004"
// ---
//
// The nested or-pattern names two of `E`'s three variants, so it does not cover
// `Some(_)` and the match is not exhaustive. The same arm written over all three
// variants does compile, which is what makes this a question about the payload and
// not about the tag: an arm that covers `Some` only where the or-pattern covers the
// payload.
enum E {
    A,
    B,
    C,
}

fn value(o: Option<E>) -> i32 {
    match o {
        Some(E::A | E::B) | None => 0,
    }
}

fn main() {
    println!("{}", value(Some(E::C)));
}
