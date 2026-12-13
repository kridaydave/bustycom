// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n0 1 2 \n"
// exit = 0
//
// `std::collections::VecDeque` is not built. Its iteration order is its
// definition — front to back — so a ring or `Vec`-backed model must match this
// exactly, and the case pins `push_front` against `push_back` rather than only
// the length.
// ---
use std::collections::VecDeque;

fn main() {
    let mut d = VecDeque::new();
    d.push_back(1);
    d.push_back(2);
    d.push_front(0);
    println!("{}", d.len());
    for v in &d {
        print!("{v} ");
    }
    println!();
}
