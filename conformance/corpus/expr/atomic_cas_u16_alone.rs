// kind = "pass"
// stdout = "3 9\n9 9\n400 401\n"
// exit = 0
//
// A 16-bit `compare_exchange` on an `AtomicU16` that is the **only** atomic width
// the program instantiates: won (the cell takes the new value), lost (it keeps the
// old one), and won again after a `store`. The lone width is the point - with an
// `AtomicU8` beside it this program printed the right bytes while the lowering was
// a 64-bit `cmpxchg` at a two-byte cell, because the neighbouring bytes happened to
// be zero. `atomic_widths_shape.rs` takes the failing arm on `AtomicI16` and the
// succeeding one on `AtomicU32`, so it could not see this; these three rows each
// instantiate one width and nothing else.
// ---
use std::sync::atomic::{AtomicU16, Ordering};

fn main() {
    let b = AtomicU16::new(3);
    let won = b.compare_exchange(3, 9, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match won { Ok(v) => v, Err(v) => v };
    println!("{} {}", shown, b.load(Ordering::SeqCst));
    let lost = b.compare_exchange(3, 77, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match lost { Ok(v) => v, Err(v) => v };
    println!("{} {}", shown, b.load(Ordering::SeqCst));
    b.store(400, Ordering::SeqCst);
    let again = b.compare_exchange(400, 401, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match again { Ok(v) => v, Err(v) => v };
    println!("{} {}", shown, b.load(Ordering::SeqCst));
}
