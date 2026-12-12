// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// `core::ops::Range` is a type this build does not have: `a..b` exists as an
// expression form, but there is no nominal `Range<T>` to name, place a value in
// or pass. The refusal names the type rather than the module.
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it, which is what a `refuse` case records.
// ---
use core::ops::Range;

fn width(range: Range<usize>) -> usize {
    range.end - range.start
}

fn main() {
    println!("{}", width(0..3));
}
