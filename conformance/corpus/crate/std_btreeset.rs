// kind = "refuse"
// code = "BUSTY002"
// stdout = "3 true false\n1 2 3 \n"
// exit = 0
//
// `std::collections` ships as a module and `BTreeSet` is not built in it. The set
// is the one collection in `serde_core`'s wall list whose model is exact rather
// than approximate: a sorted set's iteration order is its definition, so a
// `Vec`-backed model can match rustc byte for byte — and this case is written as
// the `pass` it becomes, pinning the order, the duplicate insert and both
// `contains` answers.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut s = BTreeSet::new();
    s.insert(3);
    s.insert(1);
    s.insert(2);
    s.insert(2);
    println!("{} {} {}", s.len(), s.contains(&2), s.contains(&9));
    for v in &s {
        print!("{v} ");
    }
    println!();
}
