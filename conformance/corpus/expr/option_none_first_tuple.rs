// kind = "pass"
// stdout = "got 1 2\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` first, over a two-word tuple payload —
// neither a scalar nor a reference, so the tag is the only thing that can separate the
// arms.
//
// A payload wide enough to be copied field by field: `Some((a, b))` binds each member,
// and the tag still decides which arm reads them.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This is the order that was wrong: `None` written first was read as a binding, so the
// first arm ran for both values, and only an `OptRef` scrutinee was affected.
// ---
fn main() {
    let a: Option<(u8, u8)> = Some((1u8, 2u8));
    let b: Option<(u8, u8)> = None;
    match a {
        None => println!("a none"),
        Some(x) => println!("got {} {}", x.0, x.1),
    }
    match b {
        None => println!("b none"),
        Some(x) => println!("got {} {}", x.0, x.1),
    }
}
