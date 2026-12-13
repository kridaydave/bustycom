// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
//
// A write to an `AtomicU32`, refused **at the call with the width's own name**.
// The backend can load these widths atomically and does not lower a store, so a
// program that wrote one would be a program whose ordering promise this compiler
// never kept. The `stdout` and `exit` lines are rustc's; bustc stops at the call.
// ---
use std::sync::atomic::{AtomicU32, Ordering};
fn main() { let a = AtomicU32::new(1); a.store(2, Ordering::Relaxed); println!("{}", a.load(Ordering::Relaxed)); }
