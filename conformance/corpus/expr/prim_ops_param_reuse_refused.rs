// kind = "error"
// code = "E0382"
//
// A generic body that reads its parameter twice. rustc checks the body once, for
// every instantiation, so `T: Add` alone does not license a second read: some `T`
// would not copy, and the program is E0382. This build checks the body at the
// instantiation it became, where a `u8` is copyable and the second read looks
// harmless — so the operator answers with rustc's own code rather than accepting
// it. The rule is broader than rustc, which is the acceptable side to be wrong on;
// the case beside this one is the `Copy` that licenses the reuse.
// ---
use core::ops::Add;

fn chain<T: Add<Output = T>>(a: T, b: T) -> T {
    (a + b) + b
}

fn main() {
    println!("{}", chain(9u8, 4u8));
}
