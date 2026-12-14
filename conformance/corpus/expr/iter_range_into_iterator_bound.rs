// kind = "pass"
// stdout = "6\n3\n"
// exit = 0
//
// A range value satisfies an `IntoIterator` bound: rustc implements the trait for
// `Range<T>`, `RangeFrom<T>` and `RangeInclusive<T>` and yields the bound by
// value, so `walk(0..4)` is a call rustc runs and walks. `for` over a range
// written in the `in` position was already a builtin walk here, so the bound —
// and the `Item` the bound names — was the only place a range was not an
// iterator.
// ---
fn walk<I: IntoIterator<Item = i64>>(it: I) -> i64 {
    let mut total = 0;
    for x in it {
        total += x;
    }
    total
}

fn main() {
    println!("{}", walk(0..4));
    println!("{}", walk(1i64..3));
}
