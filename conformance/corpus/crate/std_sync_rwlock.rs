// kind = "pass"
// stdout = "8\n"
// exit = 0
//
// `std::sync::RwLock`: the writer takes the handle's own word to its top bit and
// every other side reads that bit, so a writer excludes and the read after it sees
// what the writer wrote — 6, not the 5 the lock was built with. This case was a
// refusal (`RwLock`'s two calls were refused by name, because a guard taken while
// taking nothing is a lock in the shape only) and the shape that made it a pass is
// one word for both sides plus a release at the guard's end of scope. rustc's own
// answer is the `stdout` line.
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
