// One adaptor chain: `map`, `filter`, `zip`, `chain`, `flat_map`, `fold`.
fn main() {
    let nums: Vec<i32> = (1..=6).collect();
    let kept: Vec<i32> = nums.iter().map(|n| n * 10).filter(|n| n % 20 == 0).collect();
    println!("{:?}", kept);
    let pairs: Vec<(i32, char)> = nums.iter().map(|n| *n).zip("abcdef".chars()).collect();
    println!("{:?}", pairs);
    let chained: Vec<i32> = nums.iter().map(|n| *n).chain(vec![7, 8]).collect();
    println!("{:?}", chained);
    let flat: Vec<i32> = vec![vec![1, 2], vec![3]].iter().flat_map(|r| r.iter().map(|n| *n)).collect();
    println!("{:?}", flat);
    let folded = nums.iter().fold(0, |acc, n| acc + n);
    println!("{folded}");
}
