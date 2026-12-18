// kind = "pass"
// stdout = "1 2 256 257 65536 \n-2147483648 -256 -1 0 2 256 \n1 3 4294967296 4294967297 \na z Ā 😀 \n65536 256 3 2 1 \n256 3 0 -1 -256 \n"
// exit = 0
//
// The two ordered surfaces that **do not** share the runtime's key comparator, at
// the widths where a byte comparison would be wrong: `Vec::sort` compares the
// loaded elements with `icmp` (`emit_vec_sort`) and `BinaryHeap` sifts on the
// element type's own `>`. Both are correct today, and nothing pinned either above
// a byte — `vec_sort_extend.rs` sorts `3, 1, 2` and `false, true`, and
// `items/binary_heap_order.rs` drains `i64`/`u8` values, shapes a low-byte
// comparison also gets right.
//
// So this case is the vacuity guard for both: if either were ever re-pointed at
// a shared comparator, `256` would sort below `2` here and the case would say so.
// The heap lines are the same keys pushed in scrambled order, drained greatest
// first — the definition of the table — and one heap of negatives so the sign is
// decided by a value larger than a byte (`-256` against `-1`).
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut v: Vec<u32> = vec![256, 1, 65536, 2, 257];
    v.sort();
    for x in &v {
        print!("{} ", x);
    }
    println!("");

    let mut s: Vec<i32> = vec![256, -1, -256, -2147483648, 2, 0];
    s.sort();
    for x in &s {
        print!("{} ", x);
    }
    println!("");

    let mut w: Vec<u64> = vec![4294967297, 3, 4294967296, 1];
    w.sort();
    for x in &w {
        print!("{} ", x);
    }
    println!("");

    let mut c: Vec<char> = vec!['\u{100}', 'a', '\u{1F600}', 'z'];
    c.sort();
    for x in &c {
        print!("{} ", x);
    }
    println!("");

    let mut h: BinaryHeap<u32> = BinaryHeap::new();
    for k in [1u32, 256, 2, 65536, 3] {
        h.push(k);
    }
    while let Some(top) = h.pop() {
        print!("{} ", top);
    }
    println!("");

    let mut n: BinaryHeap<i32> = BinaryHeap::new();
    for k in [3i32, -1, -256, 256, 0] {
        n.push(k);
    }
    while let Some(top) = n.pop() {
        print!("{} ", top);
    }
    println!("");
}
