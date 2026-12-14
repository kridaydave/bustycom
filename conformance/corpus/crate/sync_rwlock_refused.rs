// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `std::sync::RwLock` used to be a name this build declared and would not build a
// lock under: `read` and `write` were refused by name where they were called, on
// the grounds that nothing here can contend for one. That is still true of
// threads — `std::thread` has no items and a foreign item is not an item this
// front end names — but it is not true of the lock: the handle carries a word and
// the acquire is a compare-and-exchange on it, so the side a guard takes is one no
// other guard can take, and a `try_` call reports the hold that a real one would
// have to wait for. This case is the promotion of the old refusal, unchanged: the
// same program that used to stop at the call now prints what rustc prints.
// ---
use std::sync::RwLock;

fn main() {
    let cell = RwLock::new(7);
    let read = cell.read().unwrap();
    println!("{}", *read);
}
