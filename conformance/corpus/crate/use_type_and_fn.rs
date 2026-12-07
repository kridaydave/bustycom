// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A struct and a function of one name, imported by one `use`: a name holds the type
// namespace and the value namespace at once, so the import has to bind both or the
// call cannot resolve.
// ---
mod a {
    pub struct x {
        pub n: i32,
    }

    pub fn x() -> i32 {
        2
    }
}

use crate::a::x;

fn main() {
    let s = x { n: 1 };
    println!("{}", s.n + x());
}
