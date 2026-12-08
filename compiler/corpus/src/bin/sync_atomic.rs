// `std::sync::atomic`: a value loaded and stored atomically, an add that reports
// the value it replaced, and a compare-and-exchange that reports whether it won.
// Every program in this corpus is single-threaded, so what the atomics buy here is
// ordering, not concurrency — see the note in `README.md`.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

fn main() {
    let count = AtomicUsize::new(3);
    println!("{}", count.load(Ordering::Relaxed));
    count.store(10, Ordering::SeqCst);
    println!("{}", count.load(Ordering::Acquire));
    println!("{}", count.fetch_add(5, Ordering::Release));
    println!("{}", count.load(Ordering::SeqCst));

    let won = count.compare_exchange(15, 20, Ordering::SeqCst, Ordering::SeqCst).is_ok();
    println!("{}", won);
    println!("{}", count.load(Ordering::SeqCst));
    let lost = count.compare_exchange(15, 99, Ordering::SeqCst, Ordering::SeqCst).is_ok();
    println!("{}", lost);
    println!("{}", count.load(Ordering::SeqCst));

    let wide = AtomicU64::new(4294967296);
    println!("{}", wide.fetch_add(1, Ordering::SeqCst));
    println!("{}", wide.load(Ordering::SeqCst));

    let flag = AtomicBool::new(false);
    println!("{}", flag.load(Ordering::SeqCst));
    flag.store(true, Ordering::Release);
    println!("{}", flag.load(Ordering::Acquire));
    println!("{}", flag.compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst).is_ok());
    println!("{}", flag.load(Ordering::SeqCst));
}
