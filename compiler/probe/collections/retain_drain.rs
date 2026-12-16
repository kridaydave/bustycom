// `retain` keeps what a predicate accepts; `drain` hands the rest back and empties.
fn main() {
    let mut v: Vec<i32> = (1..=8).collect();
    v.retain(|n| n % 2 == 0);
    println!("{:?} {}", v, v.len());
    let taken: Vec<i32> = v.drain(1..3).collect();
    println!("{:?} {:?}", taken, v);
    v.extend(vec![10, 12]);
    let doubled: Vec<i32> = v.iter().map(|n| n * 2).collect();
    println!("{:?}", doubled);
}
