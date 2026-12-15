// kind = "pass"
// stdout = "11\n11\n"
// exit = 0
//
// The guard a temporary was keeping. `*cell.lock().unwrap()` reads through a guard
// nothing binds: the value moves into a statement temporary and the guard is the
// only thing in that temporary, so the statement's end is where rustc drops it and
// gives the lock back. A build that never drops that temporary spins on the second
// line forever — the program hangs rather than printing a wrong number, which is why
// this case is also the one that says the release reaches a guard nobody named.
// ---
use std::sync::Mutex;

fn main() {
    let m = Mutex::new(11i64);
    let v = *m.lock().unwrap();
    println!("{}", v);
    let w = *m.lock().unwrap();
    println!("{}", w);
}
