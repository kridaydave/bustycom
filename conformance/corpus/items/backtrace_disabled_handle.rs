// kind = "pass"
// stdout = "[disabled backtrace]\n<disabled>\nDisabled\n"
// exit = 0
//
// `std::backtrace::Backtrace` is a handle this build hands out and never fills, and
// it says so: the status is `Disabled`, which is what rustc answers for a handle
// that captured nothing, and `Display`/`Debug` print rustc's placeholders for that
// state. A handle that claimed `Captured` would print `Captured` here — the falsest
// thing this type can do, because a formatter that prints a backtrace only when the
// status is `Captured` would then print an empty one under a "Stack backtrace:"
// heading.
//
// `disabled()` is the one constructor whose answer does not depend on the
// environment, so this row is the same under any `RUST_BACKTRACE`.
// ---
use std::backtrace::Backtrace;

fn main() {
    let handle = Backtrace::disabled();
    println!("[{}]", handle);
    println!("{:?}", handle);
    println!("{:?}", handle.status());
}
