// `enumerate` gives indices, `rev` walks backwards, and the pairs survive a collect.
fn main() {
    let words: Vec<&str> = vec!["a", "bb", "ccc"];
    let indexed: Vec<(usize, &&str)> = words.iter().enumerate().collect();
    for (i, w) in &indexed {
        println!("{} {}", i, w);
    }
    let backwards: Vec<(usize, &&str)> = words.iter().enumerate().rev().collect();
    println!("{:?}", backwards);
    let doubled: Vec<i32> = (1..=4).rev().map(|n| n * 2).collect();
    println!("{:?}", doubled);
}
