// kind = "pass"
// stdout = "splat 7878787878787878 7878787878787878\ncmpeq 32\nand 00000f0000000000 0000000000000000\nwide cmpeq 134217760\nwide unaligned 67108880\nwide and 0\nwide or 201326640\nwide and self 134217760\nwide or self 134217760\n"
// exit = 0
//
// The eleven byte operations memchr's `Vector` and `CmpEq` traits name, on the
// shapes those impls call them with: `splat` is the eight lanes a
// `_mm_set1_epi8` repeats, `cmpeq` the `0xFF` lanes a `_mm_cmpeq_epi8` writes,
// `and` the mask a `_mm_and_si128` keeps, and the `wide` lines the same three at
// thirty-two bytes through `_mm256_load_si256` (aligned) and
// `_mm256_loadu_si256` (one byte past it, so the alignment is the case's to
// break). `movemask` is the readout because a compare's lanes are `0xFF` or
// `0x00`, so its thirty-two bits carry every lane and no lane is unobserved.
//
// Every number is what rustc's instructions print on the same source. The
// haystack is `'a'` cycling over twenty bytes with `'x'` planted at 5 and 27, so
// the aligned mask is two bits of thirty-two and the unaligned one is the same
// two matches four bytes lower. `and`/`or` of the two compares are the rows a
// lane loop gets wrong when it walks a quarter in the wrong order: the
// intersection is empty and the union is both.
// ---
use core::arch::x86_64::{
    __m128i, __m256i, _mm_and_si128, _mm_cmpeq_epi8, _mm_cvtsi128_si64, _mm_loadu_si128,
    _mm_movemask_epi8, _mm_set1_epi8, _mm_set_epi64x, _mm_shuffle_epi32, _mm256_and_si256,
    _mm256_cmpeq_epi8, _mm256_load_si256, _mm256_loadu_si256, _mm256_movemask_epi8,
    _mm256_or_si256, _mm256_set1_epi8,
};

#[repr(align(32))]
struct Rows {
    bytes: [u8; 64],
}

fn halves(v: __m128i) -> (u64, u64) {
    (unsafe { _mm_cvtsi128_si64(v) } as u64, unsafe { _mm_cvtsi128_si64(_mm_shuffle_epi32(v, 0x4E)) } as u64)
}

fn main() {
    let mut rows = Rows { bytes: [0u8; 64] };
    let mut i = 0;
    while i < 64 {
        rows.bytes[i] = b'a' + (i as u8 % 20);
        i += 1;
    }
    rows.bytes[5] = b'x';
    rows.bytes[27] = b'x';

    let (lo, hi) = halves(unsafe { _mm_set1_epi8(b'x' as i8) });
    println!("splat {:016x} {:016x}", lo, hi);

    let chunk = unsafe { _mm_loadu_si128(rows.bytes.as_ptr() as *const __m128i) };
    let eq = unsafe { _mm_cmpeq_epi8(unsafe { _mm_set1_epi8(b'x' as i8) }, chunk) };
    println!("cmpeq {}", unsafe { _mm_movemask_epi8(eq) });
    let keep_low = unsafe { _mm_set_epi64x(0, 0x0F0F0F0F0F0F0F0F) };
    let (alo, ahi) = halves(unsafe { _mm_and_si128(eq, keep_low) });
    println!("and {:016x} {:016x}", alo, ahi);

    let wide = unsafe { _mm256_set1_epi8(b'x' as i8) };
    let aligned = unsafe { _mm256_load_si256(rows.bytes.as_ptr() as *const __m256i) };
    let unaligned = unsafe { _mm256_loadu_si256(rows.bytes.as_ptr().wrapping_add(1) as *const __m256i) };
    let weq = unsafe { _mm256_cmpeq_epi8(wide, aligned) };
    let ueq = unsafe { _mm256_cmpeq_epi8(wide, unaligned) };
    println!("wide cmpeq {}", unsafe { _mm256_movemask_epi8(weq) });
    println!("wide unaligned {}", unsafe { _mm256_movemask_epi8(ueq) });
    println!("wide and {}", unsafe { _mm256_movemask_epi8(unsafe { _mm256_and_si256(weq, ueq) }) });
    println!("wide or {}", unsafe { _mm256_movemask_epi8(unsafe { _mm256_or_si256(weq, ueq) }) });
    println!("wide and self {}", unsafe { _mm256_movemask_epi8(unsafe { _mm256_and_si256(weq, weq) }) });
    println!("wide or self {}", unsafe { _mm256_movemask_epi8(unsafe { _mm256_or_si256(weq, weq) }) });
}
