// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// TLDR: the same qualified spelling for a set — `std::collections::BTreeSet::new()`.
//
// A `BTreeSet` is its map's block at value width 0, and its constructor table had
// the same two-segment guard, so the qualified path answered `E0599` for a struct
// whose bare name it reads. The defect is the guard, not the set.
// ---
fn main() {
    let s: std::collections::BTreeSet<u8> = std::collections::BTreeSet::new();
    println!("{}", s.len());
}
