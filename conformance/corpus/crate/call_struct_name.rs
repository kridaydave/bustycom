// kind = "error"
// code = "E0423"
//
// A braced struct called as a function, with no function of that name: "expected
// function, found `struct x`", which is `E0423` — not the `E0618` a binding of the
// wrong type gets.
// ---
mod a {
    pub struct x {
        pub n: i32,
    }
}

use crate::a::x;

fn main() {
    println!("{}", x());
}
