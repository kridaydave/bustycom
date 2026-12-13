// `RwLock::read` takes the lock, and this build cannot take one. The type is
// declared so that an import of the name resolves — `serde_core`'s facade writes
// `pub use std::sync::{Mutex, RwLock};` and never locks — and the call that would
// take the lock is refused by name at the call.
//
// What is missing is measured, not assumed. It is **not** the atomic: this build
// emits `seq_cst` loads, stores and `atomicrmw` for the eight-byte widths. It is
// anything to contend with or wait on: `std::thread` is a floor module with no
// items (`std::thread::spawn` is `E0425`), `extern "C" { … }` is an item this front
// end does not name, and nothing here waits on a futex. So a guard handed out by
// this call would be a borrow taken while taking nothing, which is an API whose one
// promise it cannot keep. Poisoning has no event to record either: nothing here
// unwinds.
use std::sync::RwLock;

fn main() {
    let cell = RwLock::new(7);
    let read = cell.read().unwrap();
    println!("{}", *read);
}
