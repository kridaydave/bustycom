// kind = "pass"
// stdout = "9 4 0 [9, 7, 3, 1] true\n8 5 2\n"
// exit = 0
//
// `std::collections::BinaryHeap` is the one table whose **order** a program can see:
// `push` in any order, `pop` answers the greatest element each time. The first line
// prints the peeked value, the length after draining, the drain order and whether the
// heap is empty — a build that answered insertion order (`[3, 7, 1]`) or the least
// element first would print a different line, and one that could not lay the type out
// refused the import.
//
// The second line is the same heap at a second element width, drained into a
// `Vec<u8>` and printed element by element: one instantiation alone would not tell
// a heap keyed on the first element type from one that monomorphised.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut h: BinaryHeap<i64> = BinaryHeap::with_capacity(2);
    h.reserve(4);
    h.push(3);
    h.push(7);
    h.push(1);
    h.push(9);
    let top = match h.peek() {
        Some(v) => *v,
        None => 0,
    };
    let mut out: Vec<i64> = Vec::new();
    while let Some(v) = h.pop() {
        out.push(v);
    }
    println!("{} {} {} {:?} {}", top, out.len(), 0, out, h.is_empty());

    let mut small: BinaryHeap<u8> = BinaryHeap::new();
    small.push(2u8);
    small.push(8u8);
    small.push(5u8);
    let mut order: Vec<u8> = Vec::new();
    while let Some(v) = small.pop() {
        order.push(v);
    }
    println!("{} {} {}", order[0], order[1], order[2]);
}
