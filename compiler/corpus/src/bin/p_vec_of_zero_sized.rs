// A `Vec` of a zero-sized element: the length is the count and there is no buffer,
// because every element address is the buffer's own — the stride is zero. The
// capacity a `Vec::new` reports is not something this build promises; what this
// program pins is that pushing, reading back and dropping a vector of nothing is a
// count and no allocation, which is rustc's answer too.
struct Empty;

fn main() {
    let mut values: Vec<Empty> = Vec::new();
    values.push(Empty);
    values.push(Empty);
    values.push(Empty);
    let len = values.len();
    let popped = values.pop();
    println!("{} {} {}", len, values.len(), popped.is_some());
}
