// kind = "pass"
// stdout = "3 3 2 1 \n0\n"
// exit = 0
//
// `std::collections::BinaryHeap`: a heap's observable contract is its pop order —
// greatest first, until empty — not its internal shape, so this case pins that order
// plus the four calls `serde_core` makes on the type (`with_capacity`, `push`,
// `reserve`, `clear`) and no layout at all; `binary_heap_order.rs` pins the widths.
//
// It was written as the `refuse` it was on 2026-12-13, when `std::collections` had no
// `BinaryHeap`: the type is declared now and the row is the `pass` its own header
// promised. The program is unchanged except for one line — the values arrive in a
// `Vec` rather than an array literal, because `for v in [3, 1, 2]` is a *different*
// wall (a `for` over an array by value) that this build still refuses and this unit
// does not touch.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut h: BinaryHeap<i32> = BinaryHeap::with_capacity(4);
    let values: Vec<i32> = vec![3, 1, 2];
    for v in values {
        h.push(v);
    }
    h.reserve(8);
    print!("{} ", h.len());
    while let Some(v) = h.pop() {
        print!("{v} ");
    }
    print!("\n");
    h.clear();
    println!("{}", h.len());
}
