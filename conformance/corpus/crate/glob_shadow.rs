// kind = "pass"
// stdout = "2 3\n"
// exit = 0
//
// A local item shadows a glob of the same name, and an explicit `use` shadows a
// glob-imported one: `pick` is the crate root's own function and `other` is the
// one `use crate::b::other;` names, whatever the globs bring.
// ---
mod a {
    pub fn pick() -> i64 {
        1
    }
    pub fn other() -> i64 {
        9
    }
}

mod b {
    pub fn other() -> i64 {
        3
    }
}

use crate::a::*;
use crate::b::other;

fn pick() -> i64 {
    2
}

fn main() {
    println!("{} {}", pick(), other());
}
