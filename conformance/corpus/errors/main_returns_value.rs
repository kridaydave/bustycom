// kind = "error"
// code = "E0277"
//
// `main` may not return a value: its return type has to implement `Termination`,
// and `i32` does not. Both compilers reject the program with `E0277` and neither
// compiles it. bustyc emitted `E0580` until the type-check slice landed (#63); the
// codes agree now, so the floor's exemption for the divergence was retired rather
// than updated.
// ---
fn main() -> i32 { 7 }
