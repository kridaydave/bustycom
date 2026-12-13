// A `&mut str`: rustc accepts the parameter and the call through a `&mut String`,
// and this build has no type for one — `&str` is a reference spelled as itself, so
// there is no `&mut` twin of it. Refused by name where the parameter is written.
fn take(x: &mut str) {
    let _ = x;
}

fn main() {
    let mut s = String::from("ab");
    take(&mut s);
    println!("{}", s.len());
}
