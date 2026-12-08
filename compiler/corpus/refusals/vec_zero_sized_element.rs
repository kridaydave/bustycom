// A vector of a zero-sized type: `std`'s never allocates and reports a capacity of
// `usize::MAX`, and this build has no second layout rule for that, so it refuses
// the shape by name.
struct Empty;
fn main() {
    let v: Vec<Empty> = Vec::new();
    println!("{}", v.capacity());
}
