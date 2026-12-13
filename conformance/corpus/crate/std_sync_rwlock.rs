// kind = "refuse"
// code = "BUSTY002"
// stdout = "8\n"
// exit = 0
//
// `std::sync::RwLock` is refused by name on purpose. A read/write lock is a
// concurrency construct: `read` takes a shared exclusion and `write` an exclusive
// one, and this build runs no threads, so a guard here could only be the shape of a
// lock without the locking — the outcome worth refusing rather than shipping. (Its
// `Mutex` neighbour does ship as a non-locking guard, with that divergence documented
// in `compiler/corpus/README.md`; the difference is that `Mutex` was needed by a
// crate this build had to compile, and no such crate needs `RwLock` yet.)
//
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it.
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
