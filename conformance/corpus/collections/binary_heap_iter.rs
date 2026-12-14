// kind = "pass"
// stdout = "storage: 9 3 1 2\niter: 9 3 1 2\n0\n"
// exit = 0
//
// `BinaryHeap::iter` walks the backing vector, not the pop order: rustc's heap is
// a `Vec` whose first slot is the root, and `iter` reads slots 0..len. So a heap
// that took `3, 9, 1, 2` iterates `9 3 1 2` — the root up front, then the two
// children in the order they were pushed — while draining it pops `9 3 2 1`. A
// walk that sorted, or one that popped, prints a different sequence and fails
// here; the two forms `&h` and `h.iter()` must agree with each other and with
// rustc.
//
// The empty heap is the other end: zero turns, not one turn over nothing.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut h: BinaryHeap<i32> = BinaryHeap::new();
    h.push(3);
    h.push(9);
    h.push(1);
    h.push(2);
    print!("storage:");
    for v in &h {
        print!(" {v}");
    }
    println!("");
    print!("iter:");
    for v in h.iter() {
        print!(" {v}");
    }
    println!("");
    let empty: BinaryHeap<i32> = BinaryHeap::new();
    let mut turns = 0;
    for v in &empty {
        let _ = v;
        turns += 1;
    }
    println!("{turns}");
}
