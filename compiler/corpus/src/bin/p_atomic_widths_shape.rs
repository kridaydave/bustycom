// The six atomic widths a crate reaches for after the 64-bit family: each one's
// `size_of` and `align_of` printed before anything is loaded, because a width that
// is off by a factor is silent at the load and loud at the layout. Every line is
// what rustc prints for this program.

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
    println!("{} {}", a.load(Ordering::SeqCst), f.load(Ordering::Acquire));
}
