// kind = "pass"
// stdout = "3 9 65535\n65535 0 7\n0 65535 7\n"
// exit = 0
//
// A 16-bit cell **with a neighbour**: `b` sits immediately after `a` in a two-field
// struct, and every operation here would touch it if the instruction ran at the wrong
// width. `b` is 65535 before the exchange and 7 before the adds, so a 64-bit
// `cmpxchg` compares bytes the program never wrote (and refuses to store while still
// reporting the old value), and a 64-bit `xadd` of 1 on a cell holding 0xFFFF carries into `b`.
// The lone-width rows beside this one passed on a broken build because the bytes after
// the cell happened to be zero; this row cannot.
// ---
use std::sync::atomic::{AtomicU16, Ordering};

struct Pair { a: AtomicU16, b: AtomicU16 }

fn main() {
    let p = Pair { a: AtomicU16::new(3), b: AtomicU16::new(65535) };
    let won = p.a.compare_exchange(3, 9, Ordering::SeqCst, Ordering::SeqCst);
    let shown = match won { Ok(v) => v, Err(v) => v };
    println!("{} {} {}", shown, p.a.load(Ordering::SeqCst), p.b.load(Ordering::SeqCst));
    let carried = Pair { a: AtomicU16::new(65535), b: AtomicU16::new(7) };
    let prev = carried.a.fetch_add(1, Ordering::SeqCst);
    println!("{} {} {}", prev, carried.a.load(Ordering::SeqCst), carried.b.load(Ordering::SeqCst));
    let prev = carried.a.fetch_sub(1, Ordering::SeqCst);
    println!("{} {} {}", prev, carried.a.load(Ordering::SeqCst), carried.b.load(Ordering::SeqCst));
}
