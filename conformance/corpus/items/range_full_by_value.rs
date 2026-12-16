// kind = "pass"
// stdout = "12000\n"
// exit = 0
// ---
// The one range form that is a zero-sized type: `..` is `RangeFull`, and rustc
// passes it by value. This build now does too — a parameter of no bytes is dropped
// from both arms' signatures, so the argument moves nothing and the callee reads
// nothing. The case was written the other way round because the call site refused
// every zero-sized argument, one rule wider than the machine it guarded; what is
// still refused is a zero-sized *tagged* enum and the shipped `CStr`, which have no
// marker's shape.
//
// `RangeBounds<T> for RangeFull` is declared beside the other five impls, so the
// trait is the one rustc has — and the value crosses the call rather than only the
// type being nameable.
use core::ops::RangeBounds;

fn show<R: RangeBounds<usize>>(range: R) -> usize {
    let _ = range;
    12000
}

fn main() {
    println!("{}", show(..));
}
