// `static N: AtomicUsize = AtomicUsize::new(0)`: an initialiser that is a call is
// "constant expression required", because a `static` here is materialised per body
// from its initialiser rather than given one address. That is the wall in front of
// every counter a crate keeps at rest — `proc-macro2`'s `static WORKS: AtomicUsize`
// and its `static INIT: Once` are the first two lines of `detection.rs` that meet
// it — and it is a storage unit, not a `std::sync` one. This row pins it so that
// unit starts from a red case.
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

fn main() {
    N.store(1, Ordering::SeqCst);
    println!("{}", N.load(Ordering::SeqCst));
}
