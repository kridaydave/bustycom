// kind = "pass"
// stdout = "true true true\n"
// exit = 0
//
// `std::collections::BinaryHeap` is a name this build answers, on the path
// serde_core imports (`alloc::collections::{…, BinaryHeap, …}`, `crate_root.rs:61`)
// and on the `std` one, and the two paths are one type: a value of it crosses a
// function boundary spelled the other way. A heap with no constructor yet is a
// binding whose glue frees a block that was never made, so the drop has to be a
// no-op rather than a refusal — before this case the import itself refused with
// `BUSTY002 … BinaryHeap is not built in it yet`.
// ---
extern crate alloc;
use alloc::collections::BinaryHeap;
use std::collections::BinaryHeap as StdHeap;

struct Holder {
    heap: Option<BinaryHeap<u32>>,
}

fn widen(h: Option<StdHeap<u32>>) -> Option<BinaryHeap<u32>> {
    h
}

fn main() {
    let direct: Option<BinaryHeap<i64>> = None;
    let carried = Holder { heap: None };
    let through = widen(None);
    println!("{} {} {}", direct.is_none(), carried.heap.is_none(), through.is_none());
}
