// kind = "refuse"
// code = "BUSTY002"
// stdout = "3 3 2 1 \n0\n"
// exit = 0
//
// `std::collections::BinaryHeap` is not built: `std::collections` ships as a
// module and `BinaryHeap` is not in it. A heap's observable contract is its pop
// order — greatest first, until empty — not its internal shape, so this case pins
// that order plus the four calls `serde_core` makes on the type (`with_capacity`,
// `push`, `reserve`, `clear`) and no layout at all.
//
// The wall was measured on 2026-12-13, not assumed, because `Ord` on a bare type
// parameter is not it: `fn less<T: Ord>(a: &T, b: &T) -> bool { *a < *b }` and a
// generic struct's own `self.a < self.b` both answer rustc's ordering at two
// instantiations (`i32` and `&str`). What refuses is the storage a heap needs.
// A generic struct cannot be built with a container field — `Holder { d:
// Vec::new() }` as `Holder<i32>` is `E0308 expected {type parameter}, found
// i32`, `[T; 4]` the same — a `&Vec<T>` parameter cannot be called with a
// `&Vec<i32>` (`E0308 expected &Vec<{type parameter}>, found &[i32]`), and a
// `Vec<T>` field that does get past typeck reaches codegen as the open type
// `Vec<{type parameter}>` (`BUSTY001`). So this case is written as the `pass` it
// becomes — same path, with `kind` flipped to `pass` — in the commit that gives
// a generic container field its per-instantiation layout.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut h: BinaryHeap<i32> = BinaryHeap::with_capacity(4);
    for v in [3, 1, 2] {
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
