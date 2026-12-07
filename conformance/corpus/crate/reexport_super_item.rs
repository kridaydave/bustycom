// kind = "error"
// code = "E0364"
//
// A `pub use` of a `pub(super)` function written in the module that *can* see it:
// the item is visible at the `use`, so this is the widening rule (`E0364`), not a
// privacy one.
// ---
mod outer {
    pub(super) fn half() -> i32 {
        2
    }
}

pub use crate::outer::half;

fn main() {
    println!("{}", half());
}
