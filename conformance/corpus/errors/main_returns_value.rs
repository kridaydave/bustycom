// kind = "error"
// code = "E0580"
// rustc_code = "E0277"
//
// `main` may not return a value: its return type has to implement `Termination`,
// and `i32` does not. Both compilers reject the program and neither compiles it,
// which is the conformance that matters; the codes are not yet the same, and the
// case records both so the scoreboard can say so instead of hiding it.
// ---
fn main() -> i32 { 7 }
