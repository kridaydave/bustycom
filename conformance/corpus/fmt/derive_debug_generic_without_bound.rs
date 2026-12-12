// kind = "error"
// code = "E0277"
//
// The widening's guard, shape one: a generic type at an instantiation that is not
// `Debug`. Delegating is what makes this rustc's `E0277` rather than a refusal of
// a valid program — the derive writes the `{:?}` and the bound decides, and here
// it does not hold. rustc's own sentence names `Plain`; this build's names the
// bound, which is the wording its other `Debug`-bound rows carry.
// ---
struct Plain {
    value: u64,
}

#[derive(Debug)]
struct Inner<T> {
    v: T,
}

#[derive(Debug)]
struct Outer {
    i: Inner<Plain>,
}

fn main() {
    let o = Outer { i: Inner { v: Plain { value: 1 } } };
    println!("{:?}", o);
}
