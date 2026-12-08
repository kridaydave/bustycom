// A vector made into a binding declared something else: rustc's E0308, not its
// "type annotations needed", because the annotation is there and it is wrong.
fn main() {
    let x: i64 = Vec::new();
    println!("{}", x);
}
