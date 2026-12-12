// kind = "error"
// code = "E0382"
//
// A generic body that reads its parameter twice. rustc checks the body once, for
// every instantiation, so `T: Add` alone does not license a second read: some `T`
// would not copy, and the program is E0382. This build checks the body at the
// instantiation it became, where a `u8` is copyable and the second read looks
// harmless — so the reuse is counted on the source and answered with rustc's own
// code. The count is a syntactic approximation and over-refuses in shapes rustc
// accepts (a borrow of the parameter plus a later move); the case beside this one is
// the `Copy` that licenses the reuse.
// ---
use core::ops::Add;

fn chain<T: Add<Output = T>>(a: T, b: T) -> T {
    (a + b) + b
}

fn main() {
    println!("{}", chain(9u8, 4u8));
}
