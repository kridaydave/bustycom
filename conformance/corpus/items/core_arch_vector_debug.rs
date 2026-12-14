// kind = "pass"
// stdout = "__m128i(22, 11)\n__m128i(217020518514230019, 217020518514230019)\n__m256i(-1, -1, -1, -1)\nOne { s1: 7, v1: __m128i(2, 1) }\n16 16 16 32\n"
// exit = 0
//
// `{:?}` on the four `core::arch::x86_64` vector types. rustc's `Debug` for a
// `#[repr(simd)]` type is the tuple form with the lanes in increasing order
// (`__m128i(22, 11)` for `_mm_set_epi64x(11, 22)`), which is not the shape a
// `#[derive(Debug)]` over this build's named private fields would write — so the
// text is the one thing a vector type has to be compared on, byte for byte.
//
// The fourth line is the route a caller actually takes: memchr's `Vector` and
// `CmpEq` bounds carry `core::fmt::Debug`, and `generic::One<V>` derives it, so
// `{:?}` on the wrapper has to reach the vector type's own impl. The last line
// asks the bound for all four: `__m128` and `__m128d` have no operation in this
// build, so no program can build one to print, and the bound is what a caller
// can observe of them.
// ---
use core::arch::x86_64::{__m128, __m128d, __m128i, __m256i, _mm_set1_epi8, _mm_set_epi64x, _mm256_set1_epi8};

fn needs_debug<T: core::fmt::Debug>() -> usize {
    core::mem::size_of::<T>()
}

#[derive(Debug)]
struct One<V> {
    s1: u8,
    v1: V,
}

fn main() {
    println!("{:?}", unsafe { _mm_set_epi64x(11, 22) });
    println!("{:?}", unsafe { _mm_set1_epi8(3) });
    println!("{:?}", unsafe { _mm256_set1_epi8(-1) });
    let one = One { s1: 7, v1: unsafe { _mm_set_epi64x(1, 2) } };
    println!("{:?}", one);
    println!(
        "{} {} {} {}",
        needs_debug::<__m128>(),
        needs_debug::<__m128d>(),
        needs_debug::<__m128i>(),
        needs_debug::<__m256i>(),
    );
}
