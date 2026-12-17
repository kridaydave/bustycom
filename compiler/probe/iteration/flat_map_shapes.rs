// `flat_map` whose closure answers a sequence the chain materialises: a
// `Vec<Vec<i32>>` taken by value, the same borrowed with a `map` inside the
// closure, and a `Vec<Vec<i32>>` bound to a name and emptied by the walk. rustc
// prints three flattened lists. This build gathers each closure answer into one
// vector — the boundary beside `rev` — so every line is the same elements in the
// same order, and the last one counts them rather than their outer vectors.
fn main() {
    let owned: Vec<i32> = vec![vec![1, 2], vec![3]].into_iter().flat_map(|r| r.into_iter()).collect();
    println!("{:?}", owned);

    let borrowed: Vec<i32> = vec![vec![4, 5], vec![6]].iter().flat_map(|r| r.iter().map(|n| *n)).collect();
    println!("{:?}", borrowed);

    let rows = vec![vec![7], vec![8, 9]];
    let named: Vec<i32> = rows.into_iter().flat_map(|r| r.into_iter()).collect();
    println!("{:?}", named);

    let count = vec![vec![1, 2], vec![], vec![3]].into_iter().flat_map(|r| r.into_iter()).count();
    println!("{}", count);
}
