// The six atomic widths below eight bytes (`AtomicU8`, `U16`, `U32` and the three
// signed twins): `size_of` and `align_of` at each width before anything moves,
// then a value written and read back, `fetch_add`/`fetch_sub` at both signs, and
// both `compare_exchange` arms. Every number is compared with rustc's, so the
// program is a claim that the widths, their alignments and the wrap at eight and
// sixteen bits are the same on both compilers.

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
