// map, filter, fold, sum, zip and enumerate over one small vector.
fn main() {
    let v = vec![1, 2, 3, 4, 5, 6];
    let evens: Vec<i32> = v.iter().copied().filter(|x| x % 2 == 0).collect();
    let sum: i32 = evens.iter().sum();
    let total = v.iter().fold(0, |acc, x| acc + x);
    println!("{:?} {} {}", evens, sum, total);
    let paired: Vec<i32> = vec![1, 2].iter().copied().zip(vec![10, 20].iter().copied())
        .map(|(a, b)| a + b).collect();
    println!("{:?}", paired);
    for (i, x) in v.iter().take(3).enumerate() {
        println!("{} {}", i, x);
    }
}
