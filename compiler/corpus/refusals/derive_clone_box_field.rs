// A `Box` owns its pointee, and there is no clone of one in this build: copying the
// address would be two owners of one allocation.
#[derive(Clone)]
struct Held {
    value: Box<u64>,
}

fn main() {
    let a = Held { value: Box::new(1) };
    let b = a.clone();
    println!("{}", b.value);
}
