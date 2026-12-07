// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A nested group with two aliases and a `self` leaf in one `use`: two bindings the
// resolver has to write into the importing module's namespaces, under the names
// written rather than the names they point at.
// ---
mod a {
    pub fn f() -> i32 {
        1
    }

    pub mod deep {
        pub fn g() -> i32 {
            2
        }
    }
}

use crate::a::{self as shape, deep::g as deep_g};

fn main() {
    println!("{}", shape::f() + deep_g());
}
