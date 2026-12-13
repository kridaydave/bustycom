// kind = "pass"
// stdout = "3 9\n9 9\n"
// exit = 0
//
// The 8-bit width alone, won and lost. This one already printed rustc's bytes; it is
// here because the three together are the claim "each width's exchange stores at its
// own width", and a case that only ever passed is what proves the fix did not move
// the width that was already right.
// ---
use std::sync::atomic::{AtomicU8, Ordering};

fn main() {
    let b = AtomicU8::new(3);
    let won = b.compare_exchange(3, 9, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match won { Ok(v) => v, Err(v) => v };
    println!("{} {}", shown, b.load(Ordering::SeqCst));
    let lost = b.compare_exchange(3, 77, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match lost { Ok(v) => v, Err(v) => v };
    println!("{} {}", shown, b.load(Ordering::SeqCst));
}
