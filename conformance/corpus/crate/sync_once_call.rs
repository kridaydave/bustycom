// kind = "pass"
// stdout = "false\ninit\ntrue\ntrue\ninit\n1\n"
// exit = 0
//
// `Once::call_once` runs its closure at most once per value: the first call runs
// it and the second does not, and `is_completed` says which side of that a value is
// on. A second `Once` is a second value, so it runs its closure again — the one
// thing a flag shared between them would get wrong. `Condvar::notify_one` and
// `notify_all` with no thread waiting are no-ops in rustc too, so they are built
// rather than refused, and the last line is the program reaching them.
//
// What is *not* here is the form a crate actually writes, the one that puts a
// `Once` in a `static`. That is refused earlier than this module, at the static's
// initialiser: `sync_once_static_refused.rs` beside this case is the program that
// proves it.
// ---
use std::sync::{Condvar, Once};

fn initialize() {
    println!("init");
}

fn main() {
    let once = Once::new();
    println!("{}", once.is_completed());
    once.call_once(initialize);
    println!("{}", once.is_completed());
    once.call_once(initialize);
    println!("{}", once.is_completed());

    let second = Once::new();
    second.call_once(initialize);

    let cv = Condvar::new();
    cv.notify_one();
    cv.notify_all();
    println!("{}", 1);
}
