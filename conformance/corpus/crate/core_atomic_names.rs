// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `core::sync::atomic` is rustc's defining module for the atomics and `std` is a
// re-export of it; this build declared them under `std` only, so a crate writing
// the `core` path was refused. The re-export makes both paths one type, and the
// store/load below is a program that then runs.
// ---
use core::sync::atomic::{AtomicUsize, Ordering};

fn main() {
    let counter = AtomicUsize::new(1);
    counter.store(counter.load(Ordering::SeqCst) + 1, Ordering::SeqCst);
    println!("{}", counter.load(Ordering::SeqCst));
}
