// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `Condvar`'s three operations that mean nothing without a waiter:
// `notify_one` and `notify_all` with no thread waiting are no-ops in rustc too,
// so this build runs them. The one operation that needs a waiter — `wait`, which
// parks the calling thread until a notify wakes it — is refused by name where it
// is written: `sync_condvar_wait_refused.rs` beside this case is that program,
// written in a function nothing calls because rustc's `wait` blocks forever on
// one a program reaches.
// ---
use std::sync::Condvar;

fn main() {
    let cv = Condvar::new();
    cv.notify_one();
    cv.notify_all();
    println!("{}", 1);
}
