// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// A glob import resolves a name against an unknown set, which this build has no shape
// for: refused by name under `BUSTY002`, the code for a surface not implemented.
// ---
mod a {
    pub fn f() {}
}

use crate::a::*;

fn main() {
    f();
}
