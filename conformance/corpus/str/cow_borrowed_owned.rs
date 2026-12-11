// kind = "pass"
// stdout = "hi\nhi\nyo\n"
// exit = 0
// ---
use std::borrow::Cow;
fn main() {
    let c: Cow<str> = Cow::Borrowed("hi");
    println!("{}", c);
    println!("{}", c.as_ref());
    let o: Cow<str> = Cow::Owned("yo".to_string());
    println!("{}", o.as_ref());
}
