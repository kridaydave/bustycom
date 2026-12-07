// kind = "error"
// code = "E0365"
//
// The `{self as bb}` spelling of a `pub(crate)` module: the `self` leaf answers to
// the same widening rule as the plain spelling, so both are `E0365` and one program
// cannot get two different codes for the same mistake.
// ---
mod a {
    pub(crate) mod b {
        pub fn half() -> i32 {
            2
        }
    }
}

pub use crate::a::b::{self as bb};

fn main() {
    println!("{}", bb::half());
}
