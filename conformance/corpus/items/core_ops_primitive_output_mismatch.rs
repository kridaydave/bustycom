// kind = "error"
// code = "E0271"
//
// The other half of the primitive `Output` answer: the projection selects `u32`,
// so a supertrait that promises `i64` is rustc's E0271 for the instantiation and
// not a surface this build lacks. Answering the binding from the builtin impl can
// only be right if the answer is *compared* to what the bound wrote; a build that
// accepted any binding once the projection resolved would take this program and
// then read an i64 out of a u32-wide slot.
// ---
use std::ops::Add;

#[derive(Copy, Clone)]
struct F;

impl Add for F {
    type Output = F;
    fn add(self, rhs: F) -> F {
        F
    }
}

trait W: Copy + Add<Output = i64> {}

impl W for u32 {}

fn main() {
    println!("1");
}
