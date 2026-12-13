// kind = "refuse"
// code = "BUSTY002"
// stdout = "3 3 2 1 \n"
// exit = 0
//
// `std::collections::BinaryHeap` is not built. A heap's observable contract is
// its pop order — greatest first for the default ordering — not its internal
// shape, so the case pins `pop` until empty rather than any layout.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut h = BinaryHeap::new();
    for v in [3, 1, 2] {
        h.push(v);
    }
    print!("{} ", h.len());
    while let Some(v) = h.pop() {
        print!("{v} ");
    }
    println!();
}
