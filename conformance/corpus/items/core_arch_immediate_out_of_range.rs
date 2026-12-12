// kind = "error"
// code = "E0080"
//
// An immediate outside the range the operation holds: rustc takes it as a const
// generic and fails its own evaluation (`IMM8 doesn't fit in 8 bits`), and this
// build refuses the same literal at the same position rather than folding it to a
// lane-zeroing count and answering a number rustc never would.
// ---
use core::arch::x86_64::*;

fn main() {
    let v = unsafe { _mm_set_epi64x(0x0102030405060708, 0x1122334455667788) };
    let _ = unsafe { _mm_srli_epi64(v, 300) };
    println!("unreachable");
}
