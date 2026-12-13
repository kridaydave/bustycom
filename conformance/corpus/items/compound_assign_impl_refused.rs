// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A struct whose crate wrote `BitOrAssign` for it, assigned with the compound
// bit-or. rustc calls the trait's method and prints 5, and this build now lowers the
// compound form to that same method — `bitor_assign(&mut f, o)` — instead of reading
// it as the plain operator followed by an assignment, which is `BitOr` and not the
// trait the crate implemented. The row was a `refuse` until that lowering landed;
// the promotion is in place, on the same path.
// ---
struct F {
    bits: u32,
}

impl core::ops::BitOrAssign for F {
    fn bitor_assign(&mut self, o: F) {
        self.bits |= o.bits;
    }
}

fn main() {
    let mut f = F { bits: 1 };
    f |= F { bits: 4 };
    println!("{}", f.bits);
}
