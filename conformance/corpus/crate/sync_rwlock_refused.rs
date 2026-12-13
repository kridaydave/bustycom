// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// `std::sync::RwLock` is declared here and its two lock-taking calls are refused by
// name: nothing in this build can contend for a lock (`std::thread` is a floor
// module with no items, `extern "C" { … }` is not an item this front end names) and
// nothing waits on a futex, so a guard from `read` would be a borrow taken while
// taking nothing. The import alone is accepted — `sync_rwlock_import.rs` beside this
// case is the crate that names the type and never locks, which is the shape
// `serde_core`'s facade has.
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the call and never reaches them, which is what a `refuse` case records.
// ---
use std::sync::RwLock;

fn main() {
    let cell = RwLock::new(7);
    let read = cell.read().unwrap();
    println!("{}", *read);
}
