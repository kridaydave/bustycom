// kind = "pass"
// stdout = "[1, 2, 3]\n[4, 5, 6]\n[7, 8, 9]\n3\n"
// exit = 0
// ---
// `flat_map`: the closure answers a sequence for each item and the chain walks
// its elements. Three ordinary spellings — a temporary `Vec<Vec<i32>>` taken by
// value, the same sequence borrowed with a `map` inside the closure, and a
// `Vec<Vec<i32>>` bound to a name and emptied — plus a `count` over one that
// holds an empty inner vector, so the total is the elements rather than the
// outer length.
//
// Each answer is materialised where the closure returns it and the elements are
// appended to one vector, which is the boundary `run` puts beside `rev`; an
// element that owns storage moves into that vector rather than being copied out
// of a sequence that still frees it.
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
