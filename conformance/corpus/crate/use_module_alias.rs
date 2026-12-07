// kind = "pass"
// stdout = "1\n2\n"
// exit = 0
//
// A `use` leaf that names a module by keyword: `crate` as a whole, `crate::{self}`
// and `self` are modules, and the alias is the only thing that can name them.
// ---
mod m {
    pub fn f() -> i32 {
        1
    }

    pub fn g() -> i32 {
        2
    }
}

use crate as root;
use crate::{self as root2};
use self as here;

fn main() {
    println!("{}", root::m::f());
    println!("{}", here::root2::m::g());
}
