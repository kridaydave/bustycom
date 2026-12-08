// Two globs bring a module of one name in, and a path starts with it: rustc's
// E0659 at the path.
mod a {
    pub mod deep {
        pub fn one() -> i64 {
            1
        }
    }
}

mod b {
    pub mod deep {
        pub fn two() -> i64 {
            2
        }
    }
}

use crate::a::*;
use crate::b::*;

fn main() {
    println!("{}", deep::one());
}
