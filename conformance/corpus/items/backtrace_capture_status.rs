// kind = "pass"
// stdout = "disabled\n"
// exit = 0
//
// `Backtrace::capture()` is the constructor a program reaches for, and its status is
// the whole of what it can be trusted to say: `Disabled` here, which is rustc's
// answer when `RUST_BACKTRACE` and `RUST_LIB_BACKTRACE` both leave it unset. The row
// prints the status rather than the handle, so a build that answered `Captured` and
// then printed nothing (or an empty backtrace) fails here instead of passing.
//
// The row assumes the rig's environment is the default one: with `RUST_BACKTRACE`
// set rustc captures, and this case is then a corpus decision rather than a defect.
// ---
use std::backtrace::{Backtrace, BacktraceStatus};

fn main() {
    let handle = Backtrace::capture();
    match handle.status() {
        BacktraceStatus::Captured => println!("captured"),
        _ => println!("disabled"),
    }
}
