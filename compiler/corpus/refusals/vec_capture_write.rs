// Growing a vector a closure captured: the environment holds the vector's three
// words, and this build can read them there but not write the enclosing binding
// back, so the surface is refused by name rather than emitted half-correctly.
fn main() {
    let mut v: Vec<i32> = Vec::new();
    v.push(1);
    let mut grow = || v.push(2);
    grow();
    println!("{}", v.len());
}
