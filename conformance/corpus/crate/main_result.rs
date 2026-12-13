// kind = "pass"
// stdout = "before\n"
// exit = 1
//
// A `main` that returns a `Result`: rustc ends such a program through
// `impl<E: Debug> Termination for Result<(), E>`, which runs the body and, on
// `Err`, prints `Error: {e:?}` on stderr and exits 1. The stdout here is the
// proof the body's statements ran and the status is the report's, which is the
// half a case can hold: the harness compares stdout and the status, and the
// message itself is pinned by `cargo_plumbing.rs`'s doc-fence run, where a
// failing fence's row carries the program's stderr.
// ---
fn main() -> Result<(), String> {
    println!("before");
    Err("boom".to_string())
}
