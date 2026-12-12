// kind = "refuse"
// code = "BUSTY002"
// stdout = "12000\n"
// exit = 0
//
// The one range form that is a zero-sized type: `..` is `RangeFull`, which rustc
// passes by value and this build cannot — a parameter is passed by value here, and
// a zero-sized one has no register for it (the LLVM arm renders the parameter as
// `void` and LLVM rejects the module). The rule is resolve's, which already refuses
// a *declared* zero-sized parameter by name (`anstyle`'s `Reset`); the instantiation
// that fills `R` with `RangeFull` is what a declared signature cannot see.
//
// `RangeBounds<T> for RangeFull` is still declared beside the other five impls, so
// the trait is the one rustc has; what is refused is *passing* the value, not
// naming the type.
// ---
use core::ops::RangeBounds;

fn show<R: RangeBounds<usize>>(range: R) -> usize {
    let _ = range;
    12000
}

fn main() {
    println!("{}", show(..));
}
