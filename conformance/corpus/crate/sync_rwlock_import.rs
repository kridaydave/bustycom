// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::sync::RwLock` is a name this build declares and does not build a lock
// under: `read` and `write` are refused by name where they are called
// (`compiler/corpus/refusals/sync_rwlock_read_refused.rs`). The import is the
// other half of that decision and it is the half `serde_core` needs: its facade
// writes `pub use std::sync::{Mutex, RwLock};` and never takes a lock, so a crate
// that carries the name around must compile. This program is that crate — the
// type is named, one is built, and nothing locks it.
// ---
use std::sync::{Mutex, RwLock};

fn main() {
    let _cell: RwLock<i64> = RwLock::new(7);
    let counter = Mutex::new(2);
    println!("{}", *counter.lock().unwrap() + 1);
}
