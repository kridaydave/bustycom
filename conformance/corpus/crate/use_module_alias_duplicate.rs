// kind = "error"
// code = "E0252"
//
// Two aliases of one keyword naming one name: the second is a duplicate import,
// not a second binding of the crate root.
// ---
mod m {
    pub fn f() {}
}

use crate as root;
use crate as root;

fn main() {
    m::f();
}
