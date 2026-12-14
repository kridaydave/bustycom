// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The supertrait list `zmij` writes (`trait UInt: … + Add` binding `Output` to
// `Self` + …) over
// a primitive impl. rustc answers `<u32 as Add>::Output` from its own builtin impl
// and writes no row for it, and this build answers that projection from the same
// place — but only one of its two projection readers used to ask: the reader the
// supertrait check calls walked the crate's impl rows alone, so the presence of
// *any* user `impl Add` in the file (`Flags` below) turned the primitive
// obligation into `E0277 nothing binds Output for this instantiation`.
//
// The value printed is the user impl's, which keeps the case honest about which
// impl answers the expression: the primitive obligation is a bound check and never
// a dispatch.
// ---
use std::ops::Add;

#[derive(Copy, Clone)]
struct Flags(u16);

impl Add for Flags {
    type Output = Flags;
    fn add(self, rhs: Flags) -> Flags {
        Flags(self.0 + rhs.0)
    }
}

trait Word: Copy + Add<Output = Self> {
    type Signed: Ord;
}

impl Word for u32 {
    type Signed = i32;
}

fn main() {
    println!("{}", (Flags(1) + Flags(2)).0);
}
