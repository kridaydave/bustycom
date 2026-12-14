// kind = "pass"
// stdout = "8\n"
// exit = 0
//
// `std::sync::RwLock` was refused by name here until the lock was built: a
// read/write lock whose guards took nothing is the shape of a lock without the
// locking. It now has a word of its own — the top bit a writer's, the bits below
// it a reader count — so this program is the one the refusal stopped at, now
// running: a writer takes the value from 5 to 6 and the reader prints 6 + 2.
// `sync_rwlock_exclusion.rs` beside it is the case that holds the exclusion
// itself, with `try_read`/`try_write` reporting the other side's hold.
// ---
use std::sync::RwLock;

fn main() {
    let cell = RwLock::new(5i32);
    {
        let mut writer = cell.write().unwrap();
        *writer = *writer + 1;
    }
    let reader = cell.read().unwrap();
    println!("{}", *reader + 2);
}
