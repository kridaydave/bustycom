// kind = "pass"
// stdout = "720\n24\n2\n1\n55\n"
// exit = 0
// ---
// `product`, the reducing adaptor beside `sum`: a range in `i64`, a borrowed
// vector in `u32`, a float product, the empty sequence's identity (1), and a
// `sum` beside them so the two accumulators stay one rule.
//
// rustc's `Product<&T>` multiplies the number behind the item exactly as
// `Sum<&T>` adds it, so the borrowed arms print numbers and not addresses, and
// the empty chain answers the identity rather than nothing at all.
fn main() {
    println!("{}", (1..=6i64).product::<i64>());
    println!("{}", vec![2u32, 3, 4].iter().product::<u32>());
    println!("{}", vec![0.5f64, 4.0].iter().product::<f64>());
    let empty: Vec<i32> = Vec::new();
    println!("{}", empty.iter().product::<i32>());
    println!("{}", (1..=10).sum::<i32>());
}
