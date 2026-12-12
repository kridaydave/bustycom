// kind = "pass"
// stdout = "zero 0 0 0 0\nadd  35997803 2394019063 2280048036 2204254496\nsub  2179683 2225456871 1976741772 1766204160\nmulo 625363612 2432891000 2962769696 3164082432\nmulh 65745 45286823 75106317 101188338\nmulu 45324500 2124019832 101238299 3776057600\nor   254758767 2410663919 2145370015 2136948511\nsrli 1193046 2023406814 133024681 2271560481\nsrli63 0 0 0 0\nsll16 152578872 1297641336 4141929664 2996867200\nsll32 152709944 1298034552 4142257344 2996932736\nsrl16 2361516 288692669 266016595 248120898\nshuf 1985229328 2128394904 2309737967 19088743\ncmpg 16777215 0 4278190080 4294967040\nmask 28814\nbcd 12345678 12345678\nbcd 99999999 99999999\nbcd 100 100\nbcd 0 0\n"
// exit = 0
//
// `core::arch::x86_64`'s integer operations, on the shapes an sse2 vector kernel
// calls them with: a lane-wise add, the `div100`/`div10` reciprocal chain a BCD
// conversion is built from, the sign compare and the byte mask. rustc runs the
// instructions; this build runs the lane arithmetic the intrinsics are defined
// as, over the value's two 64-bit halves — and the two answer the same bits,
// which is the whole claim. `bcd` is the round trip that makes it self-checking:
// eight decimal digits of the input, recovered from the packed BCD, must equal
// the input in both compilers.
// ---
use core::arch::x86_64::{
    __m128i, _mm_add_epi64, _mm_cmpgt_epi8, _mm_cvtsi128_si64, _mm_movemask_epi8, _mm_mul_epu32,
    _mm_mulhi_epu16, _mm_mullo_epi16, _mm_or_si128, _mm_set1_epi64x, _mm_set_epi64x,
    _mm_setzero_si128, _mm_shuffle_epi32, _mm_slli_epi16, _mm_slli_epi32, _mm_srli_epi16,
    _mm_srli_epi64, _mm_sub_epi16,
};

const DIV10K_EXP: i32 = 40;
const DIV10K_SIG: u32 = ((1u64 << 40) / 10000 + 1) as u32;
const DIV100_SIG: u32 = ((1u32 << 19) / 100 + 1) as u32;

fn splat64(x: u64) -> __m128i {
    unsafe { _mm_set_epi64x(x as i64, x as i64) }
}

fn splat32(x: u32) -> __m128i {
    splat64(((x as u64) << 32) | x as u64)
}

fn splat16(x: u16) -> __m128i {
    let w = ((x as u64) << 48) | ((x as u64) << 32) | ((x as u64) << 16) | x as u64;
    splat64(w)
}

fn halves(v: __m128i) -> (u64, u64) {
    let lo = unsafe { _mm_cvtsi128_si64(v) } as u64;
    let hi = unsafe { _mm_cvtsi128_si64(_mm_shuffle_epi32(v, 0x4E)) } as u64;
    (hi, lo)
}

fn show(tag: &str, v: __m128i) {
    let (hi, lo) = halves(v);
    println!("{} {} {} {} {}", tag, hi >> 32, hi & 0xFFFF_FFFF, lo >> 32, lo & 0xFFFF_FFFF);
}

fn main() {
    let a = unsafe { _mm_set_epi64x(0x0123456789ABCDEF, 0x7EDCBA9876543210) };
    let b = unsafe { _mm_set_epi64x(0x0102030405060708, 0x090A0B0C0D0E0F10) };
    let one = unsafe { _mm_set1_epi64x(0x0F0F0F0F0F0F0F0F) };
    show("zero", unsafe { _mm_setzero_si128() });
    show("add ", unsafe { _mm_add_epi64(a, b) });
    show("sub ", unsafe { _mm_sub_epi16(a, b) });
    show("mulo", unsafe { _mm_mullo_epi16(a, b) });
    show("mulh", unsafe { _mm_mulhi_epu16(a, b) });
    show("mulu", unsafe { _mm_mul_epu32(a, b) });
    show("or  ", unsafe { _mm_or_si128(a, one) });
    show("srli", unsafe { _mm_srli_epi64(a, 4) });
    show("srli63", unsafe { _mm_srli_epi64(a, 63) });
    show("sll16", unsafe { _mm_slli_epi16(a, 3) });
    show("sll32", unsafe { _mm_slli_epi32(a, 3) });
    show("srl16", unsafe { _mm_srli_epi16(a, 3) });
    show("shuf", unsafe { _mm_shuffle_epi32(a, 0x1B) });
    let gt = unsafe { _mm_cmpgt_epi8(a, b) };
    show("cmpg", gt);
    println!("mask {}", unsafe { _mm_movemask_epi8(gt) } as u32);

    let xs: [u64; 4] = [12345678, 99999999, 100, 0];
    let mut i = 0;
    while i < 4 {
        let x = xs[i as usize];
        let mut digits = 0u64;
        let mut k = 0;
        while k < 8 {
            digits = digits * 10 + ((bcd8(x) >> (8 * k as u64)) & 15);
            k += 1;
        }
        println!("bcd {} {}", x, digits);
        i += 1;
    }
}

fn bcd8(x: u64) -> u64 {
    let div100 = splat32(DIV100_SIG);
    let div10 = splat16(((1u32 << 16) / 10 + 1) as u16);
    let hundred = splat32(100);
    let moddiv10 = splat16(10 * (1 << 8) - 1);
    let abcd_efgh = (x << 32).wrapping_sub(
        ((10000u64 << 32) - 1).wrapping_mul(x.wrapping_mul(DIV10K_SIG as u64) >> DIV10K_EXP),
    );
    let y = unsafe { _mm_set_epi64x(0, abcd_efgh as i64) };
    let v = unsafe {
        let y_div_100 = _mm_srli_epi16(_mm_mulhi_epu16(y, div100), 3);
        let y_mod_100 = _mm_sub_epi16(y, _mm_mullo_epi16(y_div_100, hundred));
        let z = _mm_or_si128(_mm_slli_epi32(y_mod_100, 16), y_div_100);
        _mm_sub_epi16(
            _mm_slli_epi16(z, 8),
            _mm_mullo_epi16(moddiv10, _mm_mulhi_epu16(z, div10)),
        )
    };
    unsafe { _mm_cvtsi128_si64(v) as u64 }
}
