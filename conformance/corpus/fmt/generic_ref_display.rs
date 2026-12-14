// kind = "pass"
// stdout = "hello\nworld\n"
// exit = 0
//
// The `Display` half of a generic `&T`: `{}` of the pointee reads text without
// the quotes `{:?}` writes, for a `String` (behind a one-word `&String`) and the
// unsized `str` (the two-word pair a `&str` is). A `&T` whose pointee is a `&str`
// pointer to the pair, which the formatter dereferences once before it prints.
// ---
use core::fmt::Display;

fn tell<T: ?Sized + Display>(x: &T) {
    println!("{}", x);
}

fn main() {
    let s = String::from("hello");
    tell(&s);
    let r: &str = "world";
    tell(r);
}
