// kind = "pass"
// stdout = "1 2 4 1 2 4\n1 2 4 1 2 4\n7 300 70000 -3 -300 -70000\n200 -2000000000\n-3 70000\ntrue false\n9 -300\n"
// exit = 0
//
// The six atomic widths below eight bytes, pinned to rustc's layout: `size_of`
// and `align_of` for each before anything moves, because a width off by a factor
// is silent at a load and loud at the layout, and then a value written and read
// back at each width. `AtomicU16` is two bytes at alignment 2 and `AtomicU32` four
// at 4, which is what an atomic instruction is allowed to assume and what makes a
// load of the wrong width read the wrong neighbour. The signed widths carry
// negatives through `store` and `fetch_sub`, the unsigned ones through
// `fetch_add`, and both `compare_exchange` arms are taken: one that matches and
// one that does not.
// ---
use std::sync::atomic::{AtomicI16, AtomicI32, AtomicI8, AtomicU16, AtomicU32, AtomicU8, Ordering};

fn main() {
    println!("{} {} {} {} {} {}", core::mem::size_of::<AtomicU8>(), core::mem::size_of::<AtomicU16>(), core::mem::size_of::<AtomicU32>(), core::mem::size_of::<AtomicI8>(), core::mem::size_of::<AtomicI16>(), core::mem::size_of::<AtomicI32>());
    println!("{} {} {} {} {} {}", core::mem::align_of::<AtomicU8>(), core::mem::align_of::<AtomicU16>(), core::mem::align_of::<AtomicU32>(), core::mem::align_of::<AtomicI8>(), core::mem::align_of::<AtomicI16>(), core::mem::align_of::<AtomicI32>());
    let a = AtomicU8::new(7);
    let b = AtomicU16::new(300);
    let c = AtomicU32::new(70000);
    let d = AtomicI8::new(-3);
    let e = AtomicI16::new(-300);
    let f = AtomicI32::new(-70000);
    println!("{} {} {} {} {} {}", a.load(Ordering::Relaxed), b.load(Ordering::Relaxed), c.load(Ordering::Relaxed), d.load(Ordering::Relaxed), e.load(Ordering::Relaxed), f.load(Ordering::Relaxed));
    a.store(200, Ordering::SeqCst);
    f.store(-2000000000, Ordering::SeqCst);
    println!("{} {}", a.load(Ordering::SeqCst), f.load(Ordering::Acquire));
    println!("{} {}", d.fetch_sub(1, Ordering::SeqCst), c.fetch_add(5, Ordering::SeqCst));
    println!("{} {}", c.compare_exchange(70005, 9, Ordering::SeqCst, Ordering::SeqCst).is_ok(), e.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_ok());
    println!("{} {}", c.load(Ordering::SeqCst), e.load(Ordering::SeqCst));
}
