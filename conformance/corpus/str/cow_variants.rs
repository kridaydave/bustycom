// kind = "pass"
// stdout = "borrowed hi\nowned yo\n"
// exit = 0
//
// `Cow` is rustc's two-variant enum, so `Cow::Borrowed(s)` and `Cow::Owned(s)` are
// patterns a crate can write and each one binds its own payload: the `&str` in the
// borrowed variant, the `String` in the owned one. A `Cow` that was a tag beside two
// fields answers neither pattern, and one that answered `Borrowed` alone would print
// the owned text from the wrong half.
// ---
use std::borrow::Cow;

fn main() {
    let a: Cow<str> = Cow::Borrowed("hi");
    let b: Cow<str> = Cow::Owned(String::from("yo"));
    match a {
        Cow::Borrowed(s) => println!("borrowed {}", s),
        Cow::Owned(s) => println!("owned {}", s),
    }
    match b {
        Cow::Borrowed(s) => println!("borrowed {}", s),
        Cow::Owned(s) => println!("owned {}", s),
    }
}
