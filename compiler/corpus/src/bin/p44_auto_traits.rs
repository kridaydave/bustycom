//! `Send` and `Sync` as the auto traits a crate binds with an `unsafe impl`: both
//! nameable (`core::marker::{Send, Sync}`, reached here through imports that rename
//! both), both implemented for a crate's own type, and both satisfied as bounds —
//! by a value through `Send + Sync`, and by a reference under `Sync`, which is the
//! blanket relationship rustc derives rather than one a crate writes.
//!
//! This build has a single thread of control, so the promise an auto trait makes
//! is trivially kept and nothing here could check it; what the case pins is that
//! the names exist, an `unsafe impl` binds, and a bound reads the same way as
//! rustc's.

use core::marker::Sync;
use core::marker::Send as SendMarker;

struct Shared {
    hits: u64,
}

unsafe impl SendMarker for Shared {}

unsafe impl Sync for Shared {}

fn travels<T: Send + Sync>(value: T) -> T {
    value
}

fn borrows<T: Sync>(value: &T) -> u64 {
    7
}

fn main() {
    let one = travels(Shared { hits: 41 });
    println!("{}", one.hits);

    let two = Shared { hits: 42 };
    println!("{}", borrows(&two) + two.hits);

    let three = Shared { hits: 43 };
    println!("{}", three.hits);
}
