// kind = "pass"
// stdout = "\"hi\" \"yo\"\n"
// exit = 0
//
// `{:?}` on a `Cow<str>` is its view's own debug — the quoted text — for both
// variants, which is what `Cow`'s derived `Debug` writes. It is the same view `{}`
// formats, in the other leaf.
// ---
use std::borrow::Cow;

fn main() {
    let a: Cow<str> = Cow::Borrowed("hi");
    let b: Cow<str> = Cow::Owned(String::from("yo"));
    println!("{:?} {:?}", a, b);
}
