// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// `proc-macro2` 1.0.107 writes `R: RangeBounds<usize>` in `lib.rs:188`, and that
// bound is the wall this branch leaves standing: the ten arithmetic traits are
// rows, `RangeBounds` is not. It is not cheaply declarable — `start_bound` and
// `end_bound` answer `Bound<&T>`, and neither `Bound` nor `Range` is a type this
// build has: a range here is `..` syntax and never a value, so there is no
// `Ty::Range` for a `RangeBounds` impl to be checked against. Declaring the trait
// without its methods would answer a bound this compiler cannot honour.
// ---
use core::ops::RangeBounds;

fn pick<R: RangeBounds<usize>>(range: R) -> usize {
    let _ = range;
    7
}

fn main() {
    println!("{}", pick(0..3));
}
