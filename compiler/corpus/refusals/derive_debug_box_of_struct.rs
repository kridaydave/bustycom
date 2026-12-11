// A struct behind a `Box` prints through its own `Debug` now — the derive walks
// the pointee place — so the refusal left is rustc's own: `Plain` has no
// `Debug` impl for the expansion to call (E0277, checked against rustc).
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
