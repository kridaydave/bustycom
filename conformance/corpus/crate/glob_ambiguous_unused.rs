// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// The same two globs, and neither name is used: an ambiguity is an error only
// where the name is used, so this program compiles.
// ---
mod a {
    pub fn pick() -> i64 {
        1
    }
}

mod b {
    pub fn pick() -> i64 {
        2
    }
}

use crate::a::*;
use crate::b::*;

fn main() {
    println!("ok");
}
