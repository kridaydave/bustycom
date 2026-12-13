// kind = "pass"
// stdout = "14 10\n"
// exit = 0
//
// `&v` where `v`'s own type is an untyped literal still waiting for its fallback:
// the reference's expected pointee settles it, which is the same information
// `let v: i32` would have given. Without it the borrow has an open element to
// name and refuses, and a range's `contains` could not be written with a literal
// item at all — the same shape one step away, where the range's element and the
// literal are both open and rustc's fallback decides.
// ---
fn twice(n: &i32) -> i32 {
    *n * 2
}

fn main() {
    let v = 7;
    let k = 5;
    println!("{} {}", twice(&v), twice(&k));
}
