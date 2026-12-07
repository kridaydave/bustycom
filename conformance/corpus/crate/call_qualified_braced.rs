// kind = "error"
// code = "E0423"
//
// A braced struct through a module path, called with parentheses: its fields are
// named, so it is not a constructor, and with no function of that name rustc says
// "expected function, found `m::P`" — `E0423`, not the `E0061` a constructor call
// with the wrong arity gets.
// ---
mod m {
    pub struct P {
        pub n: i32,
    }
}

fn main() {
    println!("{}", m::P());
}
