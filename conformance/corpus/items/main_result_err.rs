// kind = "pass"
// stdout = "before the error\n"
// exit = 1
// ---
// The `Err` arm of `fn main() -> Result<(), E>`, as rustc's `Termination` reports
// it: the stdout the body wrote before the error still reaches the stream, the
// error itself goes to stderr as `Error: "boom"` — words this rig does not compare
// — and the process ends with status 1. A wrong exit code is a wrong value, which
// is what this row is for.
fn main() -> Result<(), String> {
    println!("before the error");
    Err("boom".to_string())
}
