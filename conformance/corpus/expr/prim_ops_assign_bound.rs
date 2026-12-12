// kind = "pass"
// stdout = "7\ntrue\n"
// exit = 0
//
// The compound-assignment traits as bounds. Only the bound is asked here: this
// build does not lower a compound assignment yet, so a body that wrote one would
// be refused by name, and a case asserting a value through the assignment would be
// asserting something the compiler cannot do. What is answered is that a
// primitive satisfies the trait, which is what lets a crate declare such a bound
// and pass a `u8` to it.
// ---
use core::ops::{AddAssign, BitOrAssign};

fn takes_add_assign<T: AddAssign<T>>(value: T) -> u8 {
    let _ = value;
    7
}

fn takes_bitor_assign<T: BitOrAssign<T>>(value: T) -> bool {
    let _ = value;
    true
}

fn main() {
    println!("{}", takes_add_assign(1u8));
    println!("{}", takes_bitor_assign(1i64));
}
