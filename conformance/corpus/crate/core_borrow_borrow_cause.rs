// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// Promoted 2026-12-14: `core::borrow::Borrow` is built, so the wall this row pinned
// (the missing name, the `?Sized` trait argument, and a blanket
// `impl<T> Borrow<T> for T` that registered without answering a call) is gone.
// What the row still proves is the mechanism that replaced it: a generic body
// bounded by `B: Borrow<T>` calls `.borrow()` and the call is answered by the
// blanket impl, instantiated at the argument the caller passed.
//
// The answer is bound to a `u64` before it is printed. Formatting the call's
// *generic* return directly (`println!("{}", take(7u64))`) is refused by this
// build's `Display` surface — a separate wall this unit does not touch — and
// keeping it here would have pinned an unrelated limitation instead of `Borrow`.
// ---
use core::borrow::Borrow;

fn take<T, B: Borrow<T>>(b: B) -> T
where
    T: Copy,
{
    *b.borrow()
}

fn main() {
    let answer: u64 = take(7u64);
    println!("{}", answer);
}
