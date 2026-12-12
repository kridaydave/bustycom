// kind = "pass"
// stdout = "1 0 0\n281479271743489 0 0\n9223372039002259456 0 18446744073709551615\n18446744073709551615 -1\n"
// exit = 0
//
// The count at, and past, the lane's own width: an `imm8` op takes any literal
// from zero through 255, and a logical shift by a count at or past the width
// answers zero instead of shifting twice, which is what SSE2's `psrlq`/`psllw`
// do. This is the boundary the lowering's own bug lived on — `1u64 << 64`
// overflowed to a mask of one and zeroed a lane that should have kept it.
// ---
use core::arch::x86_64::*;

fn lo(v: __m128i) -> u64 {
    unsafe { _mm_cvtsi128_si64(v) as u64 }
}

fn main() {
    let v = unsafe { _mm_set_epi64x(-1, -1) };
    let a = unsafe { _mm_srli_epi64(v, 63) };
    let b = unsafe { _mm_srli_epi64(v, 64) };
    let c = unsafe { _mm_srli_epi64(v, 255) };
    let d = unsafe { _mm_srli_epi16(v, 15) };
    let e = unsafe { _mm_srli_epi16(v, 16) };
    let f = unsafe { _mm_slli_epi16(v, 16) };
    let g = unsafe { _mm_slli_epi32(v, 31) };
    let h = unsafe { _mm_slli_epi32(v, 32) };
    let i = unsafe { _mm_shuffle_epi32(v, 0x1B) };
    let j = unsafe { _mm_srli_epi64(v, 0) };
    println!("{} {} {}", lo(a), lo(b), lo(c));
    println!("{} {} {}", lo(d), lo(e), lo(f));
    println!("{} {} {}", lo(g), lo(h), lo(j));
    println!("{} {}", lo(i), unsafe { _mm_cvtsi128_si64(_mm_shuffle_epi32(i, 0x4E)) });
}
