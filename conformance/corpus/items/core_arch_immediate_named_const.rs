// kind = "pass"
// stdout = "1152921504606846975 1152921504606846975\n"
// exit = 0
//
// The immediate as a kernel writes it: a module-level `const` and a literal
// arithmetic expression, both of which rustc folds for a const-generic argument.
// Treating only a literal as constant refused the spelling real code uses, so the
// fold reads the constant and the expression; the value is the same bits either
// compiler computes.
// ---
use core::arch::x86_64::*;

const N: i32 = 4;

fn main() {
    let v = unsafe { _mm_set_epi64x(-1, -1) };
    let a = unsafe { _mm_srli_epi64(v, N) };
    let b = unsafe { _mm_srli_epi64(v, 2 + 2) };
    println!("{} {}", unsafe { _mm_cvtsi128_si64(a) }, unsafe { _mm_cvtsi128_si64(b) });
}
