// kind = "pass"
// stdout = "false true\n"
// exit = 0
//
// A text subject written through two references: `eq` declares `&Self`, and for a
// text subject `Self` is `str`, so `&s` for an `s: &str` is the `&&str` rustc's
// blanket impl takes and the texts compared are the ones behind both.
// ---
fn main() {
    let a = "a";
    let b = "b";
    println!("{} {}", PartialEq::eq(&a, &b), PartialEq::eq(&a, &a));
}
