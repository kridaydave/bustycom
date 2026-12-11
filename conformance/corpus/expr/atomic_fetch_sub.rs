// kind = "pass"
// stdout = "5\n3\n100\n"
// exit = 0
// ---
use std::sync::atomic::{AtomicUsize, AtomicU64, Ordering};
fn main() {
    let a = AtomicUsize::new(5);
    println!("{}", a.fetch_sub(2, Ordering::SeqCst));
    println!("{}", a.load(Ordering::SeqCst));
    let b = AtomicU64::new(100);
    println!("{}", b.fetch_sub(1, Ordering::SeqCst));
}
