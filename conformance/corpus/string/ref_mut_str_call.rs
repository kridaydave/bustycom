// kind = "pass"
// stdout = "ab\n"
// exit = 0
// ---
// `&mut String` where a `&mut str` is wanted: rustc's `DerefMut`, and the same
// coercion the `&String`/`&str` pair uses. The parameter is a real type here now,
// so the call is the reborrow rather than a by-name refusal.
fn take(x: &mut str) {
    let _ = x;
}

fn main() {
    let mut s = String::from("ab");
    take(&mut s);
    println!("{}", s);
}
