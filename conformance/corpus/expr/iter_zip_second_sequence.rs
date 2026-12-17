// kind = "pass"
// stdout = "[(1, 'a'), (2, 'b'), (3, 'c')]\n[(1, 7), (2, 8), (3, 9)]\n[(1, 1), (2, 2), (3, 3)]\n"
// exit = 0
// ---
// `zip`'s second side is any `IntoIterator`, and the three ordinary spellings
// beside a chain are: an iterator value (`"abc".chars()`), a sequence value by
// value (`other`, a `Vec<i32>` that `zip` moves), and a range written in place
// (`1..=6`).
//
// Each used to refuse: an iterator value and a range were "not a sequence", and a
// vector value read through a borrow handed `&T` items into a collection of
// values. rustc takes all three through `IntoIterator`, so the second side is
// materialised exactly as a chain's `collect` materialises one.
fn main() {
    let nums: Vec<i32> = (1..=3).collect();
    let letters: Vec<(i32, char)> = nums.iter().map(|n| *n).zip("abc".chars()).collect();
    println!("{:?}", letters);

    let other: Vec<i32> = vec![7, 8, 9];
    let by_value: Vec<(i32, i32)> = nums.iter().map(|n| *n).zip(other).collect();
    println!("{:?}", by_value);

    let ranged: Vec<(i32, i32)> = (1..=3).zip(1..=6).collect();
    println!("{:?}", ranged);
}
