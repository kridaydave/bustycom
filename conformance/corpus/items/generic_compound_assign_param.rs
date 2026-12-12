// kind = "pass"
// stdout = "3\n4\n"
// exit = 0
//
// A generic body that accumulates into its own by-value parameter: the compound
// addition arrives at the checker as an addition followed by an assignment, so the
// right-hand side reads `a` and the assignment puts a value back in the same place. A `Copy`-less type parameter is
// counted by source occurrence, and counting the assignment's read as a use of the
// value after it was moved refused this legal program with `E0382: use of moved
// value: a`. An assignment reinitialises the place, so the count is cleared with it;
// rustc prints 3 and 4 for these two instantiations and so does this build.
// ---
extern crate core;
use core::ops::AddAssign;

fn acc<T: AddAssign>(mut a: T, b: T) -> T {
    a += b;
    a
}

fn main() {
    let a: f64 = 1.5;
    let b: f64 = 2.5;
    println!("{}", acc(1i64, 2i64));
    println!("{}", acc(a, b));
}
