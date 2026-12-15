// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
// phrase = "`allow(unused)` on a statement"
//
// The same attribute behind the other predicate: `all()` holds on every target, so
// `allow(unused)` really is written on the `let`, and this build has no rule for an
// attribute on a statement. rustc builds and runs this program — the attribute is
// decided for a diagnostic this build does not implement — so the case is a surface
// this build declines rather than a program rustc rejects.
//
// The phrase pins the sentence to the attribute the predicate produced. A build
// that refused the `cfg_attr` itself, or that dropped it and read past what it
// wrote, would refuse a different sentence or none at all.
// ---
fn main() {
    #[cfg_attr(all(), allow(unused))]
    let y = 1;
    println!("{}", y);
}
