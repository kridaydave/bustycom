// kind = "refuse"
// code = "BUSTY002"
// phrase = "Condvar::wait"
// stdout = ""
// exit = 0
//
// `Condvar::wait` parks the calling thread until a notify wakes it, and hands the
// guard back once it has. This build has no thread to park and nothing to be woken
// from, so the call is refused by name where it is written — and written here in a
// function nothing calls, because the one thing rustc's `wait` does on a program
// that reaches it is block: the case has to be one rustc finishes. rustc compiles
// the dead function and prints nothing; bustc checks the body and stops at the
// call, which is the difference `refuse` records.
//
// The type and its three no-op operations stay built: a `notify_one` with no waiter
// means nothing in rustc either, which is why `sync_once_call.rs` calls one and runs.
// ---
use std::sync::{Condvar, Mutex, MutexGuard};

fn waits(cv: &Condvar, guard: MutexGuard<i64>) {
    let again = cv.wait(guard).unwrap();
    println!("{}", *again);
}

fn main() {
    let cv = Condvar::new();
    cv.notify_all();
}
