// `let r = &mut s;` on a `String`: the borrow is `&mut String` whether or not a
// parameter has already fixed its type, and the write through it lands in `s`.
fn take(s: &mut String) {
    s.push_str("!");
}

pub fn main() {
    let mut s = String::from("a");
    let r = &mut s;
    take(r);
    println!("{}", s.len());
}
