// One `zip`, three second sides: an iterator value (`"abc".chars()`), a sequence
// value taken by value, and a range written in place. rustc prints three pair
// lists. This build takes each through `IntoIterator` and materialises the
// second sequence, which is what a `collect` over the pair walk reads; until the
// three arms were one rule, an iterator value and a range were "not a sequence"
// and a vector name handed `&T` items into a list of values.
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
