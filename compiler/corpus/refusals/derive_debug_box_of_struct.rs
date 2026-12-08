// This build reads a `Box`'s pointee by copying it, so a struct behind a box is a
// value it does not read out of the allocation: the derive refuses the field by
// name rather than writing a `{:?}` that cannot compile.
struct Plain {
    value: u64,
}

#[derive(Debug)]
struct Held {
    boxed: Box<Plain>,
}

fn main() {
    let a = Held { boxed: Box::new(Plain { value: 1 }) };
    println!("{:?}", a);
}
