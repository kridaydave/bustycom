// kind = "error"
// code = "E0423"
//
// `use a::b::{self}` names the module and nothing else: where a function shares the
// module's name, rustc still binds only the module, and calling `b()` is "expected
// function, found module `b`". The plain spelling `use a::b;` binds both.
// ---
mod a {
    pub mod b {
        pub fn v() -> i32 {
            1
        }
    }

    pub fn b() -> i32 {
        2
    }
}

use a::b::{self};

fn main() {
    println!("{}", b());
}
