// kind = "error"
// code = "E0080"
//
// Folding must not route around the range check: a `const` holding 300 is a
// constant rustc evaluates and then rejects for the immediate, and this build
// reaches the same verdict through the folded value rather than through the
// literal it is spelled as.
// ---
use core::arch::x86_64::*;

const N: i32 = 300;

fn main() {
    let v = unsafe { _mm_set_epi64x(-1, -1) };
    let a = unsafe { _mm_srli_epi64(v, N) };
    println!("{}", unsafe { _mm_cvtsi128_si64(a) });
}
