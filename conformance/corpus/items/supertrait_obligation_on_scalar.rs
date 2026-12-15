// kind = "pass"
// stdout = "7\n8 42\nz 122\n12\n"
// exit = 0
//
// A supertrait obligation on a primitive: `trait Label: Display` implemented for
// `u32`, `u64` and `char`, each binding an associated type. The obligation is
// `u32: Display`, which this build was answering with a second rule of its own
// instead of the one every other bound uses — so it read false and printed
// `E0277 the trait bound u32: Display is not satisfied` while `println!` on the
// same type compiled. `char` is here because its `Display` is the same
// by-construction row, and the associated types because the obligation is asked
// beside their bindings.
// ---
use std::fmt::Display;

trait Label: Display {
    type Code;
    fn code(&self) -> Self::Code;
}

impl Label for u32 {
    type Code = i32;
    fn code(&self) -> i32 { *self as i32 + 1 }
}

impl Label for u64 {
    type Code = i64;
    fn code(&self) -> i64 { *self as i64 * 2 }
}

impl Label for char {
    type Code = u32;
    fn code(&self) -> u32 { *self as u32 }
}

fn show<T: Label>(value: T) -> String {
    format!("{}", value)
}

fn main() {
    println!("{}", show(7u32));
    println!("{} {}", 7u32.code(), 21u64.code());
    println!("{} {}", show('z'), 'z'.code());
    println!("{}", show(12u64));
}
