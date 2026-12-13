// kind = "pass"
// stdout = "-3 9\n-400 -401\n"
// exit = 0
//
// The signed 16-bit twin of `atomic_cas_u16_alone`, with negatives on both sides of
// the exchange: a won `compare_exchange(-3, 9)` and a won one after `store(-400)`.
// One width instantiated, nothing else.
// ---
use std::sync::atomic::{AtomicI16, Ordering};

fn main() {
    let b = AtomicI16::new(-3);
    let won = b.compare_exchange(-3, 9, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match won { Ok(v) => v, Err(v) => v };
    println!("{} {}", shown, b.load(Ordering::SeqCst));
    b.store(-400, Ordering::SeqCst);
    let again = b.compare_exchange(-400, -401, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match again { Ok(v) => v, Err(v) => v };
    println!("{} {}", shown, b.load(Ordering::SeqCst));
}
