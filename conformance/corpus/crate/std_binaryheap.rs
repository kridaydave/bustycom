// kind = "pass"
// stdout = "4 9 3 2 1 \n0\n"
// exit = 0
//
// `std::collections::BinaryHeap`: a heap's observable contract is its pop order —
// greatest first, until empty — not its internal shape, so this case pins that
// order plus the four calls `serde_core` makes on the type (`with_capacity`,
// `push`, `reserve`, `clear`) and no layout at all. `len` is readable before and
// after a drain, and `clear` forgets the elements while keeping the block.
//
// The four pushed values are `3, 1, 2, 9` and not `3, 1, 2` because of what the
// pop order can see: a push that only appends — no sift up — still answers
// `3 2 1` for `3, 1, 2`, since sifting down from the root of that two-level block
// happens to order it. The `9` pushed last is what separates the two: append-only
// answers `3 9 2 1`, and the row says so by failing. A pop order that a broken
// push reproduces is not a row about a heap.
//
// The import was the wall this case was written for (`BinaryHeap` was not built
// in `std::collections`); it now resolves and the four calls are the compiler's
// own, over a block whose order is the map key comparator's. `for v in [3, 1, 2]`
// would have been the shortest way to push three values, and it is refused for a
// reason that has nothing to do with heaps — iterating an array by value — so the
// pushes are written out and this file tests one wall only.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut h: BinaryHeap<i32> = BinaryHeap::with_capacity(4);
    h.push(3);
    h.push(1);
    h.push(2);
    h.push(9);
    h.reserve(8);
    print!("{} ", h.len());
    while let Some(v) = h.pop() {
        print!("{v} ");
    }
    print!("\n");
    h.clear();
    println!("{}", h.len());
}
