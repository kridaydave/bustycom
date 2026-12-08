// kind = "pass"
// stdout = "0 7\n"
// exit = 0
//
// A prelude-style module: its own item beside the names it re-exported with a
// glob of its own, all reached through one glob.
// ---
mod shapes {
    pub struct Point {
        pub x: i64,
    }
}

mod prelude {
    pub use crate::shapes::*;

    pub fn zero() -> i64 {
        0
    }
}

use crate::prelude::*;

fn main() {
    let p = Point { x: 7 };
    println!("{} {}", zero(), p.x);
}
