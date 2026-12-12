// kind = "error"
// code = "E0308"
//
// A marker is a value of its own type and of no other: `PhantomData` where the
// parameter says `u64` is `E0308`, which is the guard on the generic unit-struct
// constructor — a build that let a `PhantomData` value answer to `u64` would
// accept a program rustc rejects.
// ---
use core::marker::PhantomData;

fn take(n: u64) -> u64 { n }

fn main() {
    println!("{}", take(PhantomData));
}
