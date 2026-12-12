// kind = "error"
// code = "E0277"
//
// The widening's guard, shape two: the generic type itself has no `Debug` — no
// derive, no hand-written impl — so there is nothing to delegate to. Still
// `E0277`, and the failure is the checker's rather than a refusal, which is the
// whole point: a program rustc compiles and this build cannot print must not be
// the same code as a program rustc rejects.
// ---
struct Inner<T> {
    v: T,
}

#[derive(Debug)]
struct Outer {
    i: Inner<u8>,
}

fn main() {
    let o = Outer { i: Inner { v: 4u8 } };
    println!("{:?}", o);
}
