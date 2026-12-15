// kind = "pass"
// stdout = "got 7\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` first, over a reference to a one-word
// primitive — `Option<&u8>` is this build's niche'd `OptRef`, one word of address with
// the tag beside it.
//
// The row that caught the defect. A bare `None` written first was read as a binding — a
// pattern that covers every value — so the first arm ran for a `Some` and the payload
// the other arm would have printed was never reached.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This is the order that was wrong: `None` written first was read as a binding, so the
// first arm ran for both values, and only an `OptRef` scrutinee was affected.
// ---
fn main() {
    let seven: u8 = 7;
    let a: Option<&u8> = Some(&seven);
    let b: Option<&u8> = None;
    match a {
        None => println!("a none"),
        Some(x) => println!("got {}", *x),
    }
    match b {
        None => println!("b none"),
        Some(x) => println!("got {}", *x),
    }
}
