// kind = "pass"
// stdout = "got ada\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` second, over an owning three-word payload
// — `Option<String>` is the tag-beside-payload shape, and the arm that binds it by
// value takes the string out of the option.
//
// An owned payload under a moved binding: the arm's local owns the buffer once the
// pattern has taken it, so the option's own scope must not release it again.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This order was already right, and it is here as the control — a corpus of
// `Some`-first cases alone stayed green while the defect was live, so every width
// carries both.
// ---
fn main() {
    let a: Option<String> = Some(String::from("ada"));
    let b: Option<String> = None;
    match a {
        Some(x) => println!("got {}", x),
        None => println!("a none"),
    }
    match b {
        Some(x) => println!("got {}", x),
        None => println!("b none"),
    }
}
