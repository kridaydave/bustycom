// kind = "pass"
// stdout = "720\n12\n1\n24\n384\n17\n"
// exit = 0
//
// `product` is `sum`'s sibling in rustc's trait: both read the value *behind* an
// item (the `Product<&i64> for i64` impl a borrowed sequence reaches), and both
// answer the number's own type. The one place they part is the seed — `sum`
// starts at `0` and `product` at `1` — so the empty sequence's line here is the
// whole point: a product seeded at zero answers `0` for every sequence, which is
// a wrong answer that no diagnostic would show.
//
// The rest are the shapes the loop's step has to carry: a float sequence, a `u8`
// product written back at the element's own width, a `map` in front of the
// reduction, and the `sum` beside it so the two reductions are read from one file.
// ---
fn main() {
    let total: i64 = (1..=6i64).product();
    println!("{}", total);
    let scaled: f64 = vec![1.5, 2.0, 4.0].iter().product();
    println!("{}", scaled);
    let empty: Vec<i32> = vec![];
    let identity: i32 = empty.iter().product();
    println!("{}", identity);
    let bytes: u8 = [2u8, 3, 4].iter().product();
    println!("{}", bytes);
    let mapped: i32 = (1..5).map(|n| n * 2).product();
    println!("{}", mapped);
    let summed: i32 = [4, 9, -3, 7].iter().sum();
    println!("{}", summed);
}
