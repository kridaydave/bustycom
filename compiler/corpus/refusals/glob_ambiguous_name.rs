// Two glob imports bring `pick` into scope with different targets, and the body
// uses it: rustc's E0659 at the use, not at either import.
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
    println!("{}", pick());
}
