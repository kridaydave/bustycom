// kind = "error"
// code = "E0252"
//
// The same item imported twice under one name: `E0252` like any other duplicate,
// not an exemption because the two imports agree.
// ---
mod a {
    pub fn f() {}
}

use crate::a::f;
use crate::a::f;

fn main() {
    f();
}
