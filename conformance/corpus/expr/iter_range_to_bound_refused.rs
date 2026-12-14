// kind = "error"
// code = "E0277"
//
// The other side of `iter_range_into_iterator_bound.rs`: rustc implements
// `IntoIterator` for `Range`, `RangeFrom` and `RangeInclusive`, and not for the
// two shapes with an unwritten end. `RangeTo<i64>` is therefore not an iterator,
// and the bound is the E0277 rustc gives rather than a walk this build invented.
// ---
fn walk<I: IntoIterator>(it: I) -> i64 {
    let mut total = 0;
    for x in it {
        total += x;
    }
    total
}

fn main() {
    println!("{}", walk(..4));
}
