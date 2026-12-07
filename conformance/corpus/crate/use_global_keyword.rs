// kind = "error"
// code = "E0433"
//
// A global path that starts with a keyword: rustc refuses it as "global paths cannot
// start with `crate`", where a global path is a crate name and nothing else.
// ---
mod a {
    pub fn f() -> i32 {
        1
    }
}

use ::crate::a::f;

fn main() {
    println!("{}", f());
}
