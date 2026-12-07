// kind = "error"
// code = "E0252"
//
// A module and a type of one name, imported into one module by two `use`s: two
// imports of one name, which rustc calls `E0252` in either order — even though the
// name itself is legal, because one of them is a module.
// ---
mod a {
    pub mod x {
        pub fn v() -> i32 {
            1
        }
    }
}

mod b {
    pub struct x {
        pub n: i32,
    }
}

use a::x;
use b::x;

fn main() {
    println!("ok");
}
