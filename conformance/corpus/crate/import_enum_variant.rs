// kind = "pass"
// stdout = ""
// exit = 0
//
// An enum variant is a thing a `use` can name: `V` here is `a::E::V`, as a value.
// The qualified spelling has to be recognised as the variant import it is — the
// enum is not a module to walk into — rather than reported as a name that does not
// exist or as an import from another crate.
// ---
mod a {
    pub enum E {
        V,
    }
}

use crate::a::E::V;

fn main() {
    let _v = V;
}
