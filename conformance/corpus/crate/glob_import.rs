// kind = "pass"
// stdout = ""
// exit = 0
//
// A glob import brings a module's public names into scope: `use crate::a::*;`
// makes `f` name `a::f`.
// ---
mod a {
    pub fn f() {}
}

use crate::a::*;

fn main() {
    f();
}
