// A vector field is cloned element by element, so its element has to be `Clone`:
// rustc's E0277 for the bound the derived impl needs and the program does not have.
struct Plain {
    value: u64,
}

#[derive(Clone)]
struct Held {
    values: Vec<Plain>,
}

fn main() {
    let a = Held { values: Vec::new() };
    let _b = a.clone();
}
