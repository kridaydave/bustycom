// kind = "pass"
// stdout = "false\n"
// exit = 0
//
// A function's address cast to a raw pointer and stored in a `static` is one word and
// one relocation, and `memchr` writes exactly this shape for its dispatch table:
// `static FN: AtomicPtr<()> = AtomicPtr::new(detect as Fn)` inside a macro arm, with
// `type Fn = *mut ()` beside it. Two layers refused it — the constant folder wanted a
// number from the cast, and the emitter placed a function's address only in a `fn`
// pointer slot, not in `AtomicPtr`'s `*mut ()` field.
//
// The answer is read back through the atomic rather than merely produced, so the row
// fails if the address is placed as anything but the function's own symbol.
// ---
use std::sync::atomic::{AtomicPtr, Ordering};

type Fn = *mut ();

fn detect(_x: u8) -> u8 {
    0
}

static FN: AtomicPtr<()> = AtomicPtr::new(detect as Fn);

fn main() {
    println!("{}", FN.load(Ordering::Relaxed).is_null());
}
