// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses `extern crate self;` with `extern crate self; requires renaming` and no code; this build refuses it in the same words under BUSTY002 and says why (the item has no name to bind), so neither compiles the program and neither binds one"
//
// The item exists to name the crate inside itself, and `self` is a keyword rather
// than a name a path can start with: the crate's own name is what the `as` clause
// supplies, and without one there is nothing to bind.
// ---
extern crate self;

fn main() {}
