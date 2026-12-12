// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `std::arch` and `std::ffi` are the paths a crate spells these two types by, and
// rustc's `std` carries them as re-exports of `core`'s. A function pointer is
// invariant in its signature, so these two assignments only compile when
// `std::ffi::CStr` *is* `core::ffi::CStr` and `std::arch::x86_64::__m128i` *is*
// `core::arch::x86_64::__m128i` — one declaration reached by two names, not two
// types that happen to be spelled alike.
// ---
use core::ffi::CStr;

fn from_core(_: &CStr) -> i64 {
    1
}

fn takes_core(_: core::arch::x86_64::__m128i) {}

fn main() {
    let _a: fn(&std::ffi::CStr) -> i64 = from_core;
    let _b: fn(std::arch::x86_64::__m128i) = takes_core;
    println!("{}", 2);
}
