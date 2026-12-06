// kind = "error"
// code = "E0580"
//
// `main` may not return a value (the exit code of a Rust program is not its return
// value), and both compilers say so with rustc's code.
// ---
fn main() -> i32 { 7 }
