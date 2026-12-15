// kind = "pass"
// stdout = "kept 1 2\n"
// exit = 0
//
// A `#[cfg]` on a *match arm* decides whether that arm is compiled at all — the
// expression half of the rule a statement, a struct-literal field and an
// associated item already get. `proc-macro2`'s `parse.rs:187` writes both arms of
// one `match` gated on `span_locations`, and the arm this host drops is the one
// that names a tuple pattern the kept arm does not: compiling both arms reads
// `Some((lo, _frame))` here, which is a construct no build has, and refuses a
// program rustc builds.
//
// The second `match` is the same rule where every arm compiles: the arm gated on
// `span_locations` answers 100 for a zero, and this host drops it, so `one` takes
// the `_` arm's 2. A build that kept the gated arm would answer 100 and be wrong
// in a way no diagnostic would show.
// ---
fn main() {
    let mut v: Vec<(u32, u32)> = Vec::new();
    v.push((7u32, 2u32));
    let taken = match v.last() {
        #[cfg(feature = "span_locations")]
        Some((head, _tail)) => *head,
        #[cfg(not(feature = "span_locations"))]
        Some(_pair) => 1,
        None => 0,
    };
    let one = 2u32;
    let w = match one {
        #[cfg(feature = "span_locations")]
        0 => 100,
        1 => 1,
        _ => 2,
    };
    println!("kept {} {}", taken, w);
}
