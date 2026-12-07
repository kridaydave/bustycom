// kind = "error"
// code = "E0364"
//
// A `pub use` of a `pub(crate)` function widens it past the crate, which rustc
// refuses with `E0364` — a module gets `E0365` for the same rule.
// ---
mod inner {
    pub(crate) fn half() -> i32 {
        2
    }
}

pub use crate::inner::half;

fn main() {
    println!("{}", half());
}
