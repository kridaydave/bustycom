// kind = "error"
// code = "E0308"
//
// A unit variant a `use` brought into scope is that variant and not a new
// binding, so a pattern naming it against another enum is a mismatched type:
// rustc reads the name in the value namespace first, and only a name that
// resolves to nothing is a binding (which is what E0170 is about).
// ---
mod a {
    pub enum E1 {
        V,
        Other,
    }
}

mod b {
    pub enum E2 {
        V,
        W,
    }
}

use crate::a::E1::V;

fn main() {
    let x = b::E2::W;
    match x {
        V => println!("one"),
        b::E2::W => println!("two"),
    }
}
