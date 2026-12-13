// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// A `for` loop over a set: rustc walks it in whatever order its table holds, and
// this build's set is a table it has no walk for — iteration is its own unit,
// because a walk in this layout's order is not rustc's order. A single element is
// the one set whose order is not a question, which is what makes the expected
// output a row rustc's answer can fill in.
// ---
use std::collections::HashSet;

fn main() {
    let mut s: HashSet<i32> = HashSet::new();
    s.insert(1);
    for v in &s {
        println!("{}", v);
    }
}
