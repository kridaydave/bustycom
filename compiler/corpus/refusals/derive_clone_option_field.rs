// `Option` is a type the compiler owns and answers no `clone` through here, so the
// derive refuses the field rather than writing an impl that fails where it is used.
#[derive(Clone)]
struct Wrapped {
    value: Option<u64>,
}

fn main() {
    let a = Wrapped { value: None };
    let b = a.clone();
    println!("{}", b.value.is_none());
}
