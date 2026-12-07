// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// The same `{self}` spelling where the module really is public: the re-export
// binds the module under its own name and the crate calls through it.
// ---
mod a {
    pub mod b {
        pub fn half() -> i32 {
            2
        }
    }
}

pub use crate::a::b::{self};

fn main() {
    println!("{}", b::half());
}
