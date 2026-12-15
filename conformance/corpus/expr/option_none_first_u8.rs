// kind = "pass"
// stdout = "got 7\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` first, over a one-word primitive payload
// by value — `Option<u8>` keeps a tag beside its byte, so both arm orders read that
// tag.
//
// The narrowest payload this build can carry, and the control for the width: no
// reference and no owning buffer, one tag beside one byte.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This is the order that was wrong: `None` written first was read as a binding, so the
// first arm ran for both values, and only an `OptRef` scrutinee was affected.
// ---
fn main() {
    let a: Option<u8> = Some(7);
    let b: Option<u8> = None;
    match a {
        None => println!("a none"),
        Some(x) => println!("got {}", x),
    }
    match b {
        None => println!("b none"),
        Some(x) => println!("got {}", x),
    }
}
