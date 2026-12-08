// `{:?}` of a vector prints every element, so the element has to be `Debug`:
// rustc's E0277, which is the same bound its own expansion needs.
struct Plain {
    value: u64,
}

#[derive(Debug)]
struct Held {
    values: Vec<Plain>,
}

fn main() {
    let a = Held { values: Vec::new() };
    println!("{:?}", a);
}
