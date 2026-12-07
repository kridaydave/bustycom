// kind = "error"
// code = "E0255"
//
// An import binding a name an item of the same module holds: `E0255`, a code of its
// own rather than the `E0428` two items get.
// ---
mod a {
    pub fn f() {}
}

fn f() {}

use crate::a::f as f;

fn main() {
    f();
}
