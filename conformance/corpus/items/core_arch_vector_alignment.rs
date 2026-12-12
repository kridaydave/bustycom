// kind = "pass"
// stdout = "16 32 16 16\n32 16 32 16\n"
// exit = 0
//
// A vector type's alignment is half its layout: rustc's `#[repr(simd)]` versions
// are aligned to their width, so a struct that holds one is padded to that
// boundary and the whole aggregate is aligned by it. Both numbers are printed
// here, for the types and for a struct that holds a `u8` beside one — the shape a
// kernel that keeps a vector and a flag together is laid out by.
// ---
use core::arch::x86_64::{__m128, __m128d, __m128i, __m256i};

struct Sse2Row {
    tag: u8,
    lanes: __m128i,
}

struct SseRow {
    tag: u8,
    lanes: __m128,
}

fn main() {
    println!(
        "{} {} {} {}",
        core::mem::align_of::<__m128i>(),
        core::mem::align_of::<__m256i>(),
        core::mem::align_of::<__m128>(),
        core::mem::align_of::<__m128d>(),
    );
    println!(
        "{} {} {} {}",
        core::mem::size_of::<Sse2Row>(),
        core::mem::align_of::<Sse2Row>(),
        core::mem::size_of::<SseRow>(),
        core::mem::align_of::<SseRow>(),
    );
}
