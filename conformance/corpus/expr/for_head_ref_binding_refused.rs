// kind = "refuse"
// code = "BUSTY002"
// stdout = "11\n"
// exit = 0
//
// `for ref x in v.iter()`: the head binds the item by reference instead of by
// value, and this build has no `ref` binding of a whole matched value — a `ref`
// on a *payload* (`Some(ref n)`, `P { n: ref m }`) is implemented and a `ref` on
// the value itself is not. The head reaches the binder `match` uses, so the
// refusal is that binder's, at the pattern's own span.
//
// Before the head was a pattern this loop bound `x` by value and said nothing,
// which made `**x` an `E0614` in the body: a wrong answer about a program rustc
// accepts, reported a line away from the thing that was missing.
// ---
fn main() {
    let v = vec![5i64, 6];
    let mut total = 0i64;
    for ref x in v.iter() {
        total += **x;
    }
    println!("{}", total);
}
