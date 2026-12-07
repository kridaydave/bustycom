// kind = "error"
// code = "E0365"
//
// The `{self}` spelling of a re-export is the plain spelling: `pub use
// crate::a::b::{self};` widens a `pub(crate)` module exactly as `pub use
// crate::a::b;` does, so it gets the same `E0365` rather than a wider door.
// ---
mod a {
    pub(crate) mod b {
        pub fn half() -> i32 {
            2
        }
    }
}

pub use crate::a::b::{self};

fn main() {
    println!("{}", b::half());
}
