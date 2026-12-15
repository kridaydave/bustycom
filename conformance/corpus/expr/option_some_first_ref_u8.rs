// kind = "pass"
// stdout = "got 7\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` second, over a reference to a one-word
// primitive — `Option<&u8>` is this build's niche'd `OptRef`, one word of address with
// the tag beside it.
//
// The row that caught the defect. A bare `None` written first was read as a binding — a
// pattern that covers every value — so the first arm ran for a `Some` and the payload
// the other arm would have printed was never reached.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This order was already right, and it is here as the control — a corpus of
// `Some`-first cases alone stayed green while the defect was live, so every width
// carries both.
// ---
fn main() {
    let seven: u8 = 7;
    let a: Option<&u8> = Some(&seven);
    let b: Option<&u8> = None;
    match a {
        Some(x) => println!("got {}", *x),
        None => println!("a none"),
    }
    match b {
        Some(x) => println!("got {}", *x),
        None => println!("b none"),
    }
}
