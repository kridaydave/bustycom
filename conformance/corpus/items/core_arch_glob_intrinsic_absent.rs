// kind = "refuse"
// stdout = "-4222184781185039 -4222184781185039\n"
// exit = 0
// code = "BUSTY002"
//
// The glob spelling: `use core::arch::x86_64::*;` then a name this build does not
// lower. `_mm_mullo_epi32` is an sse4.1 integer op and outside the subset, so it
// is the sharpest probe of the boundary — and the refusal has to name it here
// too, not only at an explicit import, because `E0425` would call a name rustc
// resolves a typo in the crate. rustc prints the two halves it multiplies.
// ---
use core::arch::x86_64::*;

fn main() {
    let a = unsafe { _mm_set_epi64x(0x0F0F0F0F0F0F0F0F, 0x00FF00FF00FF00FF) };
    let b = unsafe { _mm_set_epi64x(0x00FF00FF00FF00FF, 0x0F0F0F0F0F0F0F0F) };
    let c = unsafe { _mm_mullo_epi32(a, b) };
    println!("{} {}", unsafe { _mm_cvtsi128_si64(c) }, unsafe { _mm_cvtsi128_si64(_mm_shuffle_epi32(c, 0x4E)) });
}
