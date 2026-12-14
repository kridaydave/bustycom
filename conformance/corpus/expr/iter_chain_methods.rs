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
// The predicate is written `|x| x % 3 != 0` and not `|x| *x > 4`: rustc hands a
// filter predicate a `&i64` and this build the `i64` itself, and an operator is the
// shape both take. A chain over a **borrowed owning element** is the sibling wall,
// pinned by `iter_chain_borrowed_element.rs`.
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
