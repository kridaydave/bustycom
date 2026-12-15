// kind = "pass"
// stdout = "got ada\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` first, over an owning three-word payload
// — `Option<String>` is the tag-beside-payload shape, and the arm that binds it by
// value takes the string out of the option.
//
// An owned payload under a moved binding: the arm's local owns the buffer once the
// pattern has taken it, so the option's own scope must not release it again.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This is the order that was wrong: `None` written first was read as a binding, so the
// first arm ran for both values, and only an `OptRef` scrutinee was affected.
// ---
fn main() {
    let a: Option<String> = Some(String::from("ada"));
    let b: Option<String> = None;
    match a {
        None => println!("a none"),
        Some(x) => println!("got {}", x),
    }
    match b {
        None => println!("b none"),
        Some(x) => println!("got {}", x),
    }
}
