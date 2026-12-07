// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A module and a function may share a name, and one `use` binds both namespaces:
// `x::v()` resolves through the module and `x()` through the value, which is what
// rustc does with a single import.
// ---
mod a {
    pub mod x {
        pub fn v() -> i32 {
            1
        }
    }

    pub fn x() -> i32 {
        2
    }
}

use crate::a::x;

fn main() {
    println!("{}", x::v() + x());
}
