// kind = "pass"
// stdout = "hi\nyo\n"
// exit = 0
// ---
use std::borrow::Cow;
fn main() {
    let c: Cow<str> = Cow::Borrowed("hi");
    println!("{}", c.into_owned());
    let d: Cow<str> = Cow::Owned(String::from("yo"));
    println!("{}", d.into_owned());
}
