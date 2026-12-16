// The reducing adaptors: `sum` over integers and floats, `product`, `min`, `max` by hand.
fn main() {
    let total: i32 = (1..=10).sum();
    let product: i64 = (1..=6i64).product();
    let floats: f64 = vec![0.5, 1.25, 2.0].iter().sum();
    println!("{} {} {}", total, product, floats);
    let mut lo = i32::MAX;
    let mut hi = i32::MIN;
    for n in [4, 9, -3, 7].iter() {
        if *n < lo {
            lo = *n;
        }
        if *n > hi {
            hi = *n;
        }
    }
    println!("{} {}", lo, hi);
}
