// kind = "error"
// code = "E0252"
//
// Two imports binding one name: `E0252`.
// ---
mod a {
    pub fn f() {}
    pub fn g() {}
}

use crate::a::f;
use crate::a::g as f;

fn main() {
    f();
}
