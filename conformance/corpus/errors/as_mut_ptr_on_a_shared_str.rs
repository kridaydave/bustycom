// kind = "error"
// code = "E0596"
//
// A `&str` is text somebody else owns, so `as_mut_ptr` on one is rustc's E0596
// whatever the binding's own `mut` says: the reference is the shared one. The
// address itself is the same `as_ptr` word — answering it would hand out a write
// to text the program does not own.
// ---
fn main() {
    let text: &str = "abc";
    let pointer = text.as_mut_ptr();
    println!("{:?}", pointer);
}
