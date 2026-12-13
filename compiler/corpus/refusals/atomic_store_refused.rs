// A write to an `AtomicU32`: declared, and refused at the call by name.

use std::sync::atomic::{AtomicU32, Ordering};
fn main() { let a = AtomicU32::new(1); a.store(2, Ordering::Relaxed); println!("{}", a.load(Ordering::Relaxed)); }
