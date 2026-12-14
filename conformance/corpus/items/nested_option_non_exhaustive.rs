// kind = "error"
// code = "E0004"
//
// TLDR: a nested pattern covers `Some(_)` only as far as it covers the payload, so
// `Some(Some(_))` beside `None` leaves `Some(None)` with no arm.
//
// The covers an arm contributes are flat per tag, and a nested arm that claimed the
// whole tag would make this match look exhaustive — the value `Some(None)` would
// then reach the block a `match` reaches only when no pattern covered it, which is
// not a diagnostic but a crash. rustc answers `E0004` for the same program, naming
// `Some(None)`; this build names `Some(_)`, which is the same refusal one tag
// shallower.
// ---
fn main() {
    let a: Option<Option<i32>> = Some(None);
    match a {
        Some(Some(n)) => println!("inner {n}"),
        None => println!("absent"),
    }
}
