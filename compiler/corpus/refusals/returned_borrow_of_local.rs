// A function that returns a reference to a type parameter may only borrow from a
// parameter that already is one. Here the body borrows a binding it declared, which
// is a reference into a frame that is gone by the time the caller reads it — rustc's
// E0515, and this build's own provenance refusal by name.
fn bad<T>(x: &T) -> &T {
    let y = 9i32;
    &y
}

fn main() {
    let a = 1i32;
    let r = bad(&a);
    println!("{}", *r);
}
