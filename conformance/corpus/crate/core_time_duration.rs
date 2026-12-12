// kind = "refuse"
// code = "BUSTY002"
// stdout = "2\n"
// exit = 0
//
// `core::time` ships as a module and `Duration` is not built in it. The path is
// walked as far as the module, so the refusal names `core::time::Duration` and not
// the `core` root above it.
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it, which is what a `refuse` case records.
// ---
use core::time::Duration;

fn main() {
    let span = Duration::from_millis(2);
    println!("{}", span.as_millis());
}
