// A supertrait obligation on a primitive: `trait Label: Display` for `u32`,
// `u64` and `char`. The build answered `u32: Display` with a rule of its own
// beside the one every other bound uses, so the impl was refused while `println!`
// on the same type compiled.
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
