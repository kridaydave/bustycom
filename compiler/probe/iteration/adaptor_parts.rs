// The adaptors without `zip`: `map`, `filter`, `fold`, `chain`, `flat_map`.
fn main() {
    let nums: Vec<i32> = (1..=6).collect();
    let kept: Vec<i32> = nums.iter().map(|n| *n * 10).filter(|n| *n % 20 == 0).collect();
    println!("{:?}", kept);
    let chained: Vec<i32> = nums.iter().map(|n| *n).chain(vec![7, 8]).collect();
    println!("{:?}", chained);
    let flat: Vec<i32> = vec![vec![1, 2], vec![3]].into_iter().flat_map(|r| r.into_iter()).collect();
    println!("{:?}", flat);
    let folded = nums.iter().fold(0, |acc, n| acc + n);
    println!("{folded}");
}
