// kind = "pass"
// stdout = "[6, 9, 5]\n3\n699\n[(0, 5), (1, 12), (2, 3), (3, 8), (4, 21), (5, 4)]\n[4, 21]\n"
// exit = 0
// ---
// Three adapters deep over a vector: heck's word pass over a split, itoa's digit
// walk over a buffer, and the `filter`-then-`map`-then-`collect` a crate writes
// wherever it selects a subset. The chain is read once per line — `filter` and
// `map` into a `Vec`, `filter` and `count`, `map` and `sum`, `enumerate` into a
// `Vec` of pairs, and `rev` then `take`.
//
// Every chain here spells `copied`, which is what takes the value out of `iter()`'s
// `&T` item: the item of a chain is rustc's item (`expr/iter_item_reference.rs`), so
// the closures below see an `i64` because the `copied` step handed them one. A chain
// over a **borrowed owning element** is the sibling wall, pinned by
// `iter_chain_borrowed_element.rs`.
fn main() {
    let nums: Vec<i64> = vec![5, 12, 3, 8, 21, 4];
    let kept: Vec<i64> = nums.iter().copied().filter(|x| x % 3 != 0).map(|x| x + 1).collect();
    println!("{:?}", kept);
    println!("{}", nums.iter().copied().filter(|x| x % 2 == 1).count());
    println!("{}", nums.iter().copied().map(|x| x * x).sum::<i64>());

    let pairs: Vec<(usize, i64)> = nums.iter().copied().enumerate().collect();
    println!("{:?}", pairs);

    let tail: Vec<i64> = nums.iter().copied().rev().take(2).collect();
    println!("{:?}", tail);
}
