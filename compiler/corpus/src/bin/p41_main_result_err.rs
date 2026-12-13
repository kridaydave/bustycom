//! The `Err` arm of `fn main() -> Result<(), E>`: the process prints the error as
//! `Error: {err:?}` on stderr — words this differential does not compare — after
//! the stdout it already wrote, and ends with status 1. rustc's build prints the
//! same line and exits 1, so the stdout and the status are the whole comparison.
fn main() -> Result<(), String> {
    println!("before the error");
    Err("boom".to_string())
}
