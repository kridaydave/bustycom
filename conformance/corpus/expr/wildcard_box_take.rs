// kind = "pass"
// stdout = "7\n7\n"
// exit = 0
//
// `*b` on a `Box` is a read of the box's pointee, not a value: a wildcard over it
// leaves the box alone, the same way it leaves a local alone. This build counted
// the read as a move and answered `E0382` on the next use of `b` until round
// three, and nothing pinned the fix, so removing it kept the corpus green.
// ---
fn main() {
    let b = Box::new(7i64);
    let _ = *b;
    println!("{}", *b);
    let c = Box::new(7i64);
    match *c { _ => {} }
    println!("{}", *c);
}
