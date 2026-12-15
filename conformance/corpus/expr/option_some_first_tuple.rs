// kind = "pass"
// stdout = "got 1 2\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` second, over a two-word tuple payload —
// neither a scalar nor a reference, so the tag is the only thing that can separate the
// arms.
//
// A payload wide enough to be copied field by field: `Some((a, b))` binds each member,
// and the tag still decides which arm reads them.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This order was already right, and it is here as the control — a corpus of
// `Some`-first cases alone stayed green while the defect was live, so every width
// carries both.
// ---
fn main() {
    let a: Option<(u8, u8)> = Some((1u8, 2u8));
    let b: Option<(u8, u8)> = None;
    match a {
        Some(x) => println!("got {} {}", x.0, x.1),
        None => println!("a none"),
    }
    match b {
        Some(x) => println!("got {} {}", x.0, x.1),
        None => println!("b none"),
    }
}
