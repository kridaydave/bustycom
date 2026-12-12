// A `for` over a range *value*: `r = 0..4` builds the `Range` struct, and the loop
// walks it exactly as `for i in 0..4` walks the counter written in place — rustc's
// `Range<i32>` is an `Iterator`, and this program printed `6` and `0 1 2 3` under it.
// The walk reads the range's own `start`/`end`, so a range built from two locals is
// the same shape as one written with literals.
fn main() {
    let r = 0..4;
    let mut total = 0;
    for i in r {
        total += i;
    }
    println!("{}", total);

    let start = 0;
    let stop = 4;
    let walk = start..stop;
    for i in walk {
        println!("{}", i);
    }
}
