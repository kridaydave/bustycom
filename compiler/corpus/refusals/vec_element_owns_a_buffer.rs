// A vector whose element holds a vector: giving an element back — on `clear`, on
// `pop`, when the vector is freed — needs the element's own glue, and this build
// has none, so the shape is refused by name rather than leaking one buffer per
// element.
struct Inner {
    v: Vec<i64>,
}
fn main() {
    let mut outer: Vec<Inner> = Vec::new();
    outer.push(Inner { v: Vec::new() });
    println!("{}", outer.len());
}
