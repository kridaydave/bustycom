// kind = "pass"
// stdout = "16 32 16 16 32\n"
// exit = 0
//
// The vector types rustc's `core::arch::x86_64` declares, reached through the
// path a vector kernel imports them by and used the only way this build lets one
// be used: as a field, an element and a size. No value of one can be built here
// (the fields are private and there is no initialiser), so the width is the whole
// contract a caller can observe — and a kernel that assumed 16 bytes for an
// `__m128i` has to get 16 bytes back.
// ---
use core::arch::x86_64::{__m128, __m128d, __m128i, __m256i};

struct Row {
    lanes: [__m128i; 2],
}

fn main() {
    println!(
        "{} {} {} {} {}",
        core::mem::size_of::<__m128i>(),
        core::mem::size_of::<__m256i>(),
        core::mem::size_of::<__m128>(),
        core::mem::size_of::<__m128d>(),
        core::mem::size_of::<Row>(),
    );
}
