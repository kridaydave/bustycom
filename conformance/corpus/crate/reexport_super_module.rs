// kind = "error"
// code = "E0365"
//
// A `pub use` of a `pub(super)` module widens it past the crate: `E0365`, the
// module's half of `E0364`, which is what the same widening of a function gets.
// ---
mod inner {
    pub(super) mod names {
        pub fn label() -> &'static str {
            "n"
        }
    }
}

pub use crate::inner::names;

fn main() {
    println!("{}", names::label());
}
