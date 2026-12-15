// kind = "pass"
// stdout = "got 7\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` second, over a one-word primitive payload
// by value — `Option<u8>` keeps a tag beside its byte, so both arm orders read that
// tag.
//
// The narrowest payload this build can carry, and the control for the width: no
// reference and no owning buffer, one tag beside one byte.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This order was already right, and it is here as the control — a corpus of
// `Some`-first cases alone stayed green while the defect was live, so every width
// carries both.
// ---
fn main() {
    let a: Option<u8> = Some(7);
    let b: Option<u8> = None;
    match a {
        Some(x) => println!("got {}", x),
        None => println!("a none"),
    }
    match b {
        Some(x) => println!("got {}", x),
        None => println!("b none"),
    }
}
