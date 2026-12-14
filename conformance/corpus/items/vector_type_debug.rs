// kind = "pass"
// stdout = "__m128i(1, 2) 16\n"
// exit = 0
//
// A vector type carries `core::fmt::Debug`, the text rustc writes for it, so a
// trait whose supertrait is `Debug` can be implemented for it. `memchr`'s
// `trait Vector: Copy + core::fmt::Debug` is refused at the bound without an impl
// to satisfy it, and this is the smallest program that asks the question.
// ---
use core::arch::x86_64::__m128i;

trait Vector: Copy + core::fmt::Debug {
    const BYTES: usize;
}

impl Vector for __m128i {
    const BYTES: usize = 16;
}

fn bytes<V: Vector>() -> usize {
    V::BYTES
}

fn main() {
    let value: __m128i = unsafe { core::arch::x86_64::_mm_set_epi64x(2, 1) };
    println!("{:?} {}", value, bytes::<__m128i>());
}
