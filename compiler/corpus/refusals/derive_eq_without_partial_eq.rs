// `Eq` is a marker over `PartialEq`: without it there is nothing to be equal by,
// which rustc reports as E0277 — "can't compare".
#[derive(Eq)]
struct Tag {
    value: u64,
}

fn main() {
    let a = Tag { value: 1 };
    let b = Tag { value: 1 };
    println!("{}", a == b);
}
