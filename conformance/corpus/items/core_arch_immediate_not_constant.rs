// kind = "error"
// code = "E0435"
//
// The same position with a value instead of a literal: rustc's const generic is a
// constant, so a parameter is `E0435` there, and this build refuses it as the same
// non-constant rather than reading a count at run time the instruction cannot.
// ---
use core::arch::x86_64::*;

fn shifts(v: __m128i, count: i32) -> __m128i {
    unsafe { _mm_slli_epi16(v, count) }
}

fn main() {
    let v = unsafe { _mm_set_epi64x(1, 2) };
    let w = shifts(v, 3);
    println!("{}", unsafe { _mm_cvtsi128_si64(w) });
}
