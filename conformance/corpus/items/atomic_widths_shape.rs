// kind = "pass"
// stdout = "1 2 4 1 2 4\n1 2 4 1 2 4\n7 300 70000 -3 -300 -70000\n7 -70000\n"
// exit = 0
//
// The six atomic widths, pinned to rustc's layout: `size_of` and `align_of` for
// each, then a value round-tripping through `new` and `load` at `Relaxed`,
// `SeqCst` and `Acquire`. Sizes first because a wrong width here is silent - an
// `AtomicU16` that loaded an `AtomicU8` would still print a number - and the
// alignment is what an atomic instruction is allowed to assume, so it is pinned
// beside it. Nothing here writes: `store`, `swap`, `fetch_add`, `fetch_sub` and
// `compare_exchange` are refused by name in this build.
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
    println!("{} {}", a.load(Ordering::SeqCst), f.load(Ordering::Acquire));
}
