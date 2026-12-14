// kind = "pass"
// stdout = "96 64 64\n3 3 3 2 1 3\n"
// exit = 0
//
// `Copy` on a wrapper over a vector type. A `#[derive(Copy)]` on `struct One<V>`
// writes `impl<V: Copy> Copy for One<V>`, whose bound is read with `V` open and
// answered by the argument: `__m128i` and `__m256i` are `Copy` as rustc's are, so
// `One<__m256i>` is, and `Wide` — a pair of them, the shape memchr's avx2 `One`,
// `Two`, `Three` and `Finder` each are — is copyable too. Without `__m256i`'s own
// impl the derive reports E0204 for `Wide` while rustc accepts the program.
//
// The two ends are read separately: `requires_copy` asks the bound, and `a` is
// read three times through two copies, which is the value-level half (a build
// that moved it answers E0382). `_mm_cvtsi128_si64` and `_mm_shuffle_epi32` are
// here so the copy carries bytes a reader can check — rustc prints the same six
// numbers from the same instructions.
// ---
use core::arch::x86_64::{__m128i, __m256i, _mm_cvtsi128_si64, _mm_set_epi64x, _mm_shuffle_epi32};

#[derive(Clone, Copy)]
struct One<V> {
    s1: u8,
    v1: V,
}

#[derive(Clone, Copy)]
struct Wide {
    narrow: One<__m128i>,
    wide: One<__m256i>,
}

fn requires_copy<T: Copy>() -> usize {
    core::mem::size_of::<T>()
}

fn halves(v: __m128i) -> (i64, i64) {
    (unsafe { _mm_cvtsi128_si64(v) }, unsafe { _mm_cvtsi128_si64(_mm_shuffle_epi32(v, 0x4E)) })
}

fn main() {
    println!(
        "{} {} {}",
        requires_copy::<Wide>(),
        requires_copy::<One<__m256i>>(),
        core::mem::size_of::<One<__m256i>>(),
    );
    let a: One<__m128i> = One { s1: 3, v1: unsafe { _mm_set_epi64x(1, 2) } };
    let b = a;
    let c = a;
    let (bl, bh) = halves(b.v1);
    let (cl, ch) = halves(c.v1);
    println!("{} {} {} {} {} {}", a.s1, b.s1, c.s1, bl, bh, cl + ch);
}
