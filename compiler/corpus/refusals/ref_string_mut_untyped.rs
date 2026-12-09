// A `&mut String` borrow whose type nothing settles: the checker has no reference
// to a built-in type that owns a buffer, so a borrow that is not held against a
// `&mut String` parameter is refused by name rather than given a write it cannot
// carry.
fn take(s: &mut String) {
    s.push_str("!");
}

fn main() {
    let mut s = String::from("a");
    let r = &mut s;
    take(r);
    println!("{}", s.len());
}
