// kind = "error"
// code = "E0255"
//
// A `pub use` of a `pub(crate)` module under the name that module already holds here:
// the name conflict is rustc's first error, ahead of the widening it would also
// cause.
// ---
pub(crate) mod x {
    pub fn v() -> i32 {
        1
    }
}

pub use crate::x;

fn main() {
    println!("{}", x::v());
}
