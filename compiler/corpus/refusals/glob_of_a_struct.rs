// A glob names a module's names; a struct is not a module, and rustc refuses it
// as an unresolved import rather than walking into the type.
struct S {
    x: i64,
}

use crate::S::*;

fn main() {}
