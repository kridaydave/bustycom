// kind = "pass"
// stdout = "16 8\n24 8\n16 8\n16 8\n16 8\n4 4\n16 8\n"
// exit = 0
//
// Every type this slice declares, laid out the way rustc lays it out: the handle,
// both rwlock guards, `MutexGuard`, `OnceLock`, and `Once`'s one `u32` state word.
// `RwLock` is 24 because rustc's carries a poison word beside the futex word and
// the data; the word is part of the shape even though nothing here unwinds, which
// is why it is declared rather than dropped.
// ---
use std::sync::{Mutex, MutexGuard, Once, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

fn main() {
    println!("{} {}", core::mem::size_of::<Mutex<i64>>(), core::mem::align_of::<Mutex<i64>>());
    println!("{} {}", core::mem::size_of::<RwLock<i64>>(), core::mem::align_of::<RwLock<i64>>());
    println!("{} {}", core::mem::size_of::<MutexGuard<i64>>(), core::mem::align_of::<MutexGuard<i64>>());
    println!("{} {}", core::mem::size_of::<RwLockReadGuard<i64>>(), core::mem::align_of::<RwLockReadGuard<i64>>());
    println!("{} {}", core::mem::size_of::<RwLockWriteGuard<i64>>(), core::mem::align_of::<RwLockWriteGuard<i64>>());
    println!("{} {}", core::mem::size_of::<Once>(), core::mem::align_of::<Once>());
    println!("{} {}", core::mem::size_of::<OnceLock<i64>>(), core::mem::align_of::<OnceLock<i64>>());
}
