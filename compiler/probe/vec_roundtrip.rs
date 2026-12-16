// A vector filled in a loop, read back by index, and rebuilt by an adaptor.
fn main() {
    let mut v: Vec<i32> = Vec::new();
    for i in 0..5 {
        v.push(i * i);
    }
    let doubled: Vec<i32> = v.iter().map(|x| x * 2).collect();
    println!("{:?}", doubled);
    println!("{} {}", v.len(), v[3]);
}
