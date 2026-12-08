// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A `use` written inside a function body brings its names into that block, and
// they are out of scope below it.
// ---
mod a {
    pub fn f() -> i64 {
        4
    }
}

fn main() {
    use crate::a::*;
    println!("{}", f());
}
