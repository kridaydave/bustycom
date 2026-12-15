// kind = "error"
// code = "E0308"
//
// `Type::method(args)` is rustc's fully-qualified call: it does no autoref, so the
// first argument has to be the reference the method declares. `Vec::len` takes
// `&self`, so `Vec::len(v)` is a type mismatch — the receiver is written, and
// nothing takes a reference to it here. A build that accepted it would be
// answering a call rustc refuses.
// ---
fn main() {
    let v: Vec<i32> = vec![1, 2, 3];
    println!("{}", Vec::len(v));
}
