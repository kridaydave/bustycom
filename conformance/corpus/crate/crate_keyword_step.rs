// kind = "error"
// code = "E0433"
//
// A keyword in a step rather than at the start: `crate::crate::a` is `E0433`,
// "`crate` in paths can only be used in start position".
// ---
mod a {
    pub fn f() {}
}

fn main() {
    crate::crate::a::f();
}
