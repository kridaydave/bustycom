// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A braced struct and a function of one name in the same module, called through the
// module path: the function is the callee, and the struct of that name does not
// change the answer.
// ---
mod m {
    pub struct P {
        pub n: i32,
    }

    pub fn P() -> i32 {
        3
    }
}

fn main() {
    println!("{}", m::P());
}
