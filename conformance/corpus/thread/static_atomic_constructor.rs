// kind = "pass"
// stdout = "7 false\n"
// exit = 0
//
// A `static` initialised by one of the atomics' own constructors — an
// `AtomicUsize` built by `AtomicUsize::new(3)`, and a `Once` built by
// `Once::new()`. rustc declares those constructors `const fn`, so they are
// constant expressions; this build's prelude modelled them as ordinary functions,
// and a `static` initialiser may not run code, so it refused the declaration with
// a "constant expression required" whose reason was "initialised with a call".
//
// `proc-macro2` writes exactly these two statics, at its `detection.rs` line 4, so
// the crate could not get past its own `static`s once the resolve walls ahead of
// them were closed.
//
// The numbers are the assertion, not the shape: `7` is the `3` the initialiser
// carried plus the `4` stored at run time, so a `static` that was zeroed rather
// than initialised reads `4`; `false` is a `Once` that has not run, so one
// defaulted to its completed state reads `true`. The `stdout` and `exit` lines are
// what rustc does with this program.
// ---
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;

static WORKS: AtomicUsize = AtomicUsize::new(3);
static INIT: Once = Once::new();

fn main() {
    WORKS.store(WORKS.load(Ordering::Relaxed) + 4, Ordering::Relaxed);
    println!("{} {}", WORKS.load(Ordering::Relaxed), INIT.is_completed());
}
